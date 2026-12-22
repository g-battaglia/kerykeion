//! Signature-preserving composition of existing location/environment owners.
//! Explicit providers remain lazy at native credential/cache selection stages;
//! absent providers use the historical public core entry without a snapshot.

use kerykeion_core::{
    backend::EphemerisBackend,
    foundation::{error::Result, models::Subject},
    subjects::{
        location::{GeonamesTransport, LocationData, LocationLookup},
        subject::{HostIsoSubjectError, IsoUtcData},
    },
};

/// Convert an aware sky bound with the current invocation's host-path service.
/// The existing core policy retains parsing, short circuits, conversion/fold
/// rules and errors. An explicit environment miss never consults process state.
pub(crate) fn sky_moment(
    value: Option<&str>,
    command: &str,
    timezone: Option<&str>,
) -> Result<crate::call::cli_handlers::IsoMoment> {
    crate::call::cli_sky::sky_moment_with_paths(
        value,
        command,
        timezone,
        crate::invocation_services::timezone_paths,
    )
}

/// Attach a sky bound's zone using the same invocation-owned lazy path service.
/// Aware bounds and absent zones retain their original no-lookup branches;
/// native attachment/error policy remains in the existing core owner.
pub(crate) fn attach_tz_offset(
    value: &str,
    timezone: Option<&str>,
    command: &str,
) -> Result<String> {
    crate::call::cli_sky::attach_tz_offset_with_paths(
        value,
        timezone,
        command,
        crate::invocation_services::timezone_paths,
    )
}

/// Resolve the same typed location with the current invocation environment.
/// Complete/offline inputs perform no environment lookup. Existing core warning,
/// cache, transport and coordinate policies own all defaults and errors.
pub(crate) fn resolve_online_location<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
) -> Result<LocationData> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::location::resolve_online_location_with_environment(
            request,
            transport,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::location::resolve_online_location(request, transport)
    }
}

/// Prepare the unchanged ISO prefix with the invocation's lazy environment.
/// Parsing/location/host order stays in Core. The caller receives the resolved
/// birth/offset and exact round-trip operands before attaching producer hooks;
/// no backend, model copy or calculation runs during this forwarding boundary.
pub(crate) fn prepare_iso_host<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<kerykeion_core::subjects::subject::CompleteIsoBirth, HostIsoSubjectError> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::subject::prepare_complete_iso_host_with_transport_and_environment(
            data,
            transport,
            paths,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::subject::prepare_complete_iso_host_with_transport(
            data, transport, paths,
        )
    }
}

/// Compose the Source complete-civil owner with the invocation's lazy location
/// environment. The core retains configuration/location/calendar/host ordering;
/// an explicit miss never consults process variables and all checked causes survive.
pub(crate) fn create_subject_from_complete_civil_source_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &kerykeion_core::subjects::subject::BirthData,
    transport: &T,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, kerykeion_core::subjects::subject::HostSubjectError> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::subject::create_subject_from_complete_civil_source_with_transport_and_environment(
            backend,
            data,
            transport,
            paths,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::subject::create_subject_from_complete_civil_source_with_transport(
            backend, data, transport, paths,
        )
    }
    .map(|value| crate::subject_presentation::subject(backend, value))
}

/// Compose the checked current owner with the same lazy invocation environment
/// and clock. Capture/location/clock/host/birth ordering remains in core, and no
/// selected data or original error is projected before the consuming writer.
pub(crate) fn create_subject_from_current_time_host_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &kerykeion_core::subjects::subject::CurrentData,
    transport: &T,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, kerykeion_core::subjects::subject::HostSubjectError> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::subject::create_subject_from_current_time_host_with_transport_and_services(
            backend,
            data,
            transport,
            paths,
            crate::invocation_services::now_utc,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::subject::create_subject_from_current_time_host_with_transport_and_clock(
            backend,
            data,
            transport,
            paths,
            crate::invocation_services::now_utc,
        )
    }
    .map(|value| crate::subject_presentation::subject(backend, value))
}

/// Prepare current civil fields with the same invocation environment and clock.
/// Capture, host conversion, missing-key/local-clock and error order remain in
/// the existing core prefix. This adapter performs no calculation or fallback.
pub(crate) fn prepare_current_host<T: GeonamesTransport + ?Sized>(
    data: &kerykeion_core::subjects::subject::CurrentData,
    transport: &T,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<
    kerykeion_core::subjects::subject::BirthData,
    kerykeion_core::subjects::subject::HostSubjectError,
> {
    if crate::invocation_services::environment().is_some() {
        kerykeion_core::subjects::subject::prepare_complete_current_host_with_transport_and_services(
            data,
            transport,
            paths,
            crate::invocation_services::now_utc,
            &|key| crate::invocation_services::var(key).ok(),
        )
    } else {
        kerykeion_core::subjects::subject::prepare_complete_current_host_with_transport_and_clock(
            data,
            transport,
            paths,
            crate::invocation_services::now_utc,
        )
    }
}
