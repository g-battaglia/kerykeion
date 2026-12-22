//! Native command clock forwarding at existing subject-resolution boundaries.
//!
//! Invocation services select only the UTC primitive. Core keeps all location,
//! missing-field, timezone, validation, tracing and numerical stage decisions.
use kerykeion_core::{
    backend::EphemerisBackend,
    foundation::{error::Result, models::Subject},
    subjects::{location::GeonamesTransport, subject::BirthData},
};

/// Preserve the legacy constructor signature for all existing native callers.
/// The core samples the supplied callback at its original lazy resolver stage;
/// no clock is read here and no earlier failed location is bypassed.
pub(crate) fn create_subject_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
) -> Result<Subject> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::subject::create_subject_with_transport_and_services(
            backend,
            data,
            transport,
            crate::invocation_services::now_utc,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::subject::create_subject_with_transport_and_clock(
            backend,
            data,
            transport,
            crate::invocation_services::now_utc,
        )
    }
    .map(|value| crate::subject_presentation::subject(backend, value))
}
