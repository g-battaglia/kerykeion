//! Resolve factory input before entering the shared subject calculation.
//!
//! Birth, ISO-UTC and current-time routes retain their own clock/timezone rules.
//! Each route converges on an owned prepared request; the calculation pipeline
//! then uses the caller's configured backend. Location resolution never chooses
//! another engine or substitutes ephemeris data.
use super::{
    BirthData, BirthPointSelection, ChartConfiguration, CurrentData, IsoUtcData, pipeline,
    preparation::SubjectProducer, resolve,
};
use crate::backend::EphemerisBackend;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::time::{check_iso_round_trip, parse_iso_utc_fields};
use crate::subjects::location::{
    DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS, GeonamesTransport, IsoLocationLookup, LocationData,
    LocationLookup, LocationWarning, SealedTransport,
};

/// Optional invocation-scoped environment lookup with unchanged string values.
/// Missing providers retain each resolver's existing host lookup; a supplied
/// callback's `None` is an absent variable. This alias adds no lookup or fallback.
type EnvironmentLookup<'a> = Option<&'a dyn Fn(&str) -> Option<String>>;

/// Create a complete natal/event subject from birth data (offline path).
///
/// This is the `from_birth_data(..., online = false)` counterpart: `tz_str`,
/// `lat` and `lng` are required; `city`/`nation` default to
/// Greenwich/GB. Missing date/time components default to the current moment
/// in the subject's timezone. Standalone host TZif paths honor `PYTHONTZPATH`,
/// including an empty override; no embedded timezone fallback is used. The
/// location resolves without any network call.
///
/// # Errors
///
/// * Invalid input/configuration (unknown timezone, ambiguous wall time
///   without `is_dst`, bad values) → [`KerykeionError`] user errors.
/// * `online = true` → [`KerykeionError::UnsupportedCapability`]: use
///   [`create_subject_with_transport`] with a [`GeonamesTransport`] instead.
/// * Required calculation failure (Sun, Moon, houses) → the whole creation
///   fails; optional bodies degrade to [`crate::foundation::models::EphemerisWarning`] entries.
pub fn create_subject<B: EphemerisBackend + ?Sized>(
    backend: &B,
    data: &BirthData,
) -> Result<Subject> {
    if data.online {
        return Err(KerykeionError::UnsupportedCapability {
            operation: "online GeoNames location lookup".to_owned(),
            reason: "the offline entry point performs no network lookup; use create_subject_with_transport with a GeonamesTransport".to_owned(),
        });
    }
    create_subject_with_transport(backend, data, &SealedTransport)
}

/// Create a complete natal/event subject, resolving missing
/// coordinates/timezone through `transport` when `data.online` is set.
///
/// This is the `from_birth_data` counterpart with the location block wired:
/// offline inputs (or a complete online request) never touch `transport`;
/// a city lookup or a coordinates-only timezone resolution goes through
/// the injectable [`GeonamesTransport`], so callers choose the network
/// (a real client with credentials) or prove there is none (a stub, or
/// the [`SealedTransport`] refusal). Lookup failures surface as
/// [`KerykeionError::NetworkError`] with the source's verbatim texts.
///
/// The GeoNames username, cache TTL and warning suppression ride
/// [`BirthData`], like the factory keyword arguments; the cache store
/// resolves from the explicit override, the environment, the process-global
/// default or the per-user default (see
/// [`crate::subjects::location::resolve_cache_name`]).
///
/// # Example
///
/// ```no_run
/// // A stub transport keeps the doctest offline while exercising the
/// // online resolution path end to end (needs a backend to cast).
/// use kerykeion_core::subjects::location::{GeonamesTransport, TransportError};
/// use serde_json::Value;
///
/// struct Stub;
///
/// impl GeonamesTransport for Stub {
///     fn search_city(
///         &self,
///         _: &kerykeion_core::subjects::location::CitySearchQuery,
///     ) -> Result<Value, TransportError> {
///         Ok(serde_json::json!({
///             "geonames": [
///                 {"name": "Rome", "lat": "41.9028", "lng": "12.4964", "countryCode": "IT"}
///             ]
///         }))
///     }
///
///     fn timezone_for(
///         &self,
///         _: &kerykeion_core::subjects::location::TimezoneQuery,
///     ) -> Result<Value, TransportError> {
///         Ok(serde_json::json!({"timezoneId": "Europe/Rome"}))
///     }
/// }
/// ```
///
/// # Errors
///
/// Same as [`create_subject`], plus [`KerykeionError::NetworkError`] when
/// the lookup fails or the payload has no usable data.
pub fn create_subject_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
) -> Result<Subject> {
    create_subject_with_transport_and_clock(backend, data, transport, chrono::Utc::now)
}

/// Create a legacy native subject with an explicit lazy UTC clock service.
///
/// Seconds, configuration and location resolve before the clock; the existing
/// request owner then captures it once at its original position, including for
/// complete civil input. Missing fields, timezone/calendar and calculation
/// policy retain their existing order. Standalone host paths are read after
/// the clock, even for complete fields. The callback returns an actual UTC
/// instant without precomputing local fields or changing location/transport.
///
/// # Errors
///
/// The same checked input, location, timezone and backend failures as
/// [`create_subject_with_transport`]; a failed earlier stage never samples it.
pub fn create_subject_with_transport_and_clock<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> Result<Subject> {
    create_subject_with_services_using(backend, data, transport, clock, None, None, None)
}

/// Create a native subject with lazy UTC and environment primitives.
///
/// The same birth prefix owns seconds/configuration/location decisions. Only
/// an actual location lookup reads the supplied environment at its existing
/// credential/cache stages; it is not snapshotted before validation. The clock
/// then runs at the original resolver stage, never before location succeeds.
/// `PYTHONTZPATH` is read once after the clock, with absent and empty values
/// retaining standalone path semantics and no embedded database fallback.
///
/// # Errors
///
/// The same input/location/timezone/backend failures as
/// [`create_subject_with_transport`]. Explicit environment misses are handled
/// by the existing location policy, without process-environment fallback.
pub fn create_subject_with_transport_and_services<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> Result<Subject> {
    create_subject_with_services_using(backend, data, transport, clock, Some(getenv), None, None)
}

/// Create a legacy birth subject with lazy services and synchronous producer hooks.
///
/// Missing civil fields use the same single UTC clock sample and host-timezone
/// resolution as [`create_subject_with_transport_and_services`]. Coordinates
/// remain north/east degrees and altitude remains meters. An absent environment
/// provider retains the existing host lookup; a supplied provider's missing
/// value remains absent, without a second process-environment read.
///
/// The existing [`SubjectProducer`] protocol runs at its original pipeline
/// stages, including polar fallback before sect/positions and point omission
/// before later public warning records. The caller owns the producer for this
/// call; no event is buffered or replayed after a later failure. Without this
/// entry point, all existing constructors retain their hook-free execution.
///
/// # Errors
///
/// Retains the original input/configuration/location/clock/timezone/backend
/// errors and their ordering. A producer error propagates immediately, before
/// subsequent calculation stages; no backend selection or numerical fallback
/// is introduced.
pub fn create_subject_with_transport_and_services_and_producer<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: EnvironmentLookup<'_>,
    producer: &mut dyn SubjectProducer,
) -> Result<Subject> {
    create_subject_with_services_using(
        backend,
        data,
        transport,
        clock,
        getenv,
        None,
        Some(producer),
    )
}

/// Forward optional primitive services through the single existing prefix and
/// executor. None preserves host behavior; callbacks stay lazy in their owners.
fn create_subject_with_services_using<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: EnvironmentLookup<'_>,
    zone: Option<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
    producer: Option<&mut dyn SubjectProducer>,
) -> Result<Subject> {
    let (config, location) = resolve_birth_inputs(data, transport, getenv, None)?;
    create_subject_from_location(
        backend,
        data,
        &config,
        &location,
        clock,
        BirthLocationServices {
            getenv,
            zone,
            producer,
        },
    )
}

/// Validate seconds and chart configuration, then resolve the observing site.
///
/// This order determines which error or warning the caller sees first.
/// Coordinates remain degrees north/east and altitude remains meters. Clock,
/// timezone and ephemeris work belong to later stages.
fn resolve_birth_inputs<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    getenv: EnvironmentLookup<'_>,
    warning: LocationWarning<'_>,
) -> Result<(ChartConfiguration, LocationData)> {
    checked_birth_seconds(i64::from(data.seconds))?;

    let config = crate::subjects::subject_configuration::from_birth_data(data)?;

    let request = LocationLookup {
        city: data.city.as_deref(),
        nation: data.nation.as_deref(),
        lng: data.lng,
        lat: data.lat,
        tz_str: data.tz_str.as_deref(),
        online: data.online,
        geonames_username: data.geonames_username.as_deref(),
        cache_expire_after_days: data
            .cache_expire_after_days
            .unwrap_or(DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
        suppress_geonames_warning: data.suppress_geonames_warning,
        cache_name: None,
    };
    let mut location = crate::subjects::location::resolve_online_location_with_services(
        request, transport, getenv, warning,
    )?;
    location.altitude = data.altitude;
    Ok((config, location))
}

/// Admit whole civil seconds before configuration and location resolution.
///
/// The public birth factory accepts seconds from zero through 59 inclusive.
/// Negative values and larger integers return the existing date-time error;
/// no clock, timezone, location service or backend is consulted.
pub fn checked_birth_seconds(seconds: i64) -> Result<u8> {
    if !(0..=59).contains(&seconds) {
        return Err(KerykeionError::InvalidDateTime(format!(
            "seconds={seconds} out of range 0-59"
        )));
    }
    Ok(seconds as u8)
}

/// Neutral checked subject error alias, preserving the existing ISO error type.
pub type HostSubjectError = HostIsoSubjectError;

/// Create a subject from complete civil fields with explicitly configured host paths.
///
/// Seconds/configuration/location/point selection retain the existing birth
/// order. Complete local fields require no clock; CE uses proleptic Gregorian
/// years1 through9999, BCE the existing Julian/longitude-LMT branch. Modern folds
/// and gaps use the current offset-based selector; only synthetic LMT changes
/// to observer longitude. A supplied offset bypasses lookup. The checked request
/// enters the existing PreparedSubject executor once, with no embedded fallback.
/// Caller owns environment capture/path diagnostics. This complete-field API
/// stays clock-free; the default birth constructor owns its clock/path reads.
///
/// # Errors
///
/// Original configuration/location/point/civil/backend failures and host key,
/// selected IO/TZif/conversion causes are retained. Missing civil fields refuse
/// explicitly instead of reading a clock. No failed stage retries another engine.
pub fn create_subject_from_complete_civil_host_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, HostSubjectError> {
    create_complete_civil_using(backend, data, transport, paths, false, None)
}

/// Create complete CE input with the existing Source-native datetime error profile.
///
/// Seconds/configuration/location and point selection keep the checked birth
/// order. The shared Civil boundary uses the native timing constructor's
/// CPython 3.14 field domain/messages, wrapping its component error as the Source
/// application error before timezone lookup. Complete online coordinates do not
/// fetch GeoNames. BCE, folds, gaps, offsets and the calculation executor remain
/// unchanged. No clock/default resolution, second calendar or Python execution
/// occurs. The existing typed complete-host API retains its own error contract.
///
/// # Errors
/// Missing complete fields and ordinary configuration/location/backend failures
/// retain their existing checked categories. Invalid CE components use
/// ApplicationError with the Source prefix/detail/suffix and its owned original
/// constructor cause; selected host data causes stay checked. No Python exception
/// object or physical traceback frame is synthesized.
pub fn create_subject_from_complete_civil_source_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, HostSubjectError> {
    create_complete_civil_using(backend, data, transport, paths, true, None)
}

/// Create the same Source civil subject with a lazy location environment.
/// Configuration/location still precede point/calendar/zone preparation. The
/// callback serves only existing credential/cache stages and explicit misses
/// never fall back to process variables. Complete coordinates perform no lookup.
///
/// # Errors
/// The checked error and owned cause contract is identical to
/// [`create_subject_from_complete_civil_source_with_transport`].
pub fn create_subject_from_complete_civil_source_with_transport_and_environment<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<Subject, HostSubjectError> {
    create_complete_civil_using(backend, data, transport, paths, true, Some(getenv))
}

/// Forward a selected CE constructor profile through the one checked pipeline.
/// The configuration/location prefix and prepared executor each run once; no
/// error text is parsed and the original complete-host API selects its typed
/// primitive without an implicit Source-policy change.
fn create_complete_civil_using<B: EphemerisBackend + ?Sized, T: GeonamesTransport + ?Sized>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    source_datetime: bool,
    getenv: EnvironmentLookup<'_>,
) -> std::result::Result<Subject, HostSubjectError> {
    Ok(
        prepare_complete_civil_using(data, transport, paths, source_datetime, getenv)?
            .calculate(backend)
            .result?,
    )
}

/// Prepare typed birth data against an explicit host timezone configuration.
///
/// Complete civil fields use the Source Gregorian/Julian and longitude-LMT
/// rules. Missing fields are filled from the current instant in the resolved
/// subject zone by the existing native resolver. This stage performs location
/// and timezone IO only; it never selects an ephemeris or calculates positions.
/// Latitude/longitude are degrees, altitude meters and offsets whole seconds.
///
/// # Errors
/// The existing ordered configuration, location, civil and timezone failures
/// propagate with their original causes. No timezone or engine fallback runs.
pub fn prepare_subject_birth<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    prepare_subject_birth_with_environment(data, transport, paths, None, warning)
}

/// Prepare birth data with the existing lazy location environment and a local
/// selection-warning sink. Units, ordering and defaults follow
/// [`prepare_subject_birth`]; `getenv: None` retains ordinary environment lookup,
/// while an explicit provider's missing value never falls back to process state.
/// The callback is read only when the existing location policy needs it.
///
/// # Errors
/// Preserves location, host-time, configuration and sink failures at their
/// original stages. No clock, location or selection work is repeated.
pub fn prepare_subject_birth_with_environment<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: EnvironmentLookup<'_>,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    prepare_subject_birth_with_points(
        data,
        transport,
        paths,
        getenv,
        resolve::BirthPoints::Pending(Some(warning)),
        false,
        None,
    )
}

/// Prepare public birth data after its point and star selection has run.
///
/// `selection` supplies the point and fixed-star lists in place of those in
/// `data`. Its perspective must match the typed birth perspective. Location
/// and civil preparation use the same rules as [`prepare_subject_birth`].
/// No selection warning, catalog lookup or backend calculation is repeated.
/// Set `seconds_from_clock` when the caller explicitly requests the current
/// second in the subject's timezone. Other supplied civil fields stay intact.
pub fn prepare_subject_birth_with_selection<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    selection: BirthPointSelection,
    seconds_from_clock: bool,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    prepare_selected_birth(data, transport, paths, selection, seconds_from_clock, None)
}

/// Prepare a selected birth and project its GeoNames advisory to the caller.
///
/// The sink is called before lookup when Core resolves the shared default
/// credential and the request enables warnings. The birth fields and clock
/// follow [`prepare_subject_birth_with_selection`].
///
/// # Errors
///
/// Propagates preparation failures and stops before lookup if the sink fails.
pub fn prepare_subject_birth_with_selection_and_warning<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    selection: BirthPointSelection,
    seconds_from_clock: bool,
    warning: &dyn Fn(&str) -> Result<()>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    prepare_selected_birth(
        data,
        transport,
        paths,
        selection,
        seconds_from_clock,
        Some(warning),
    )
}

fn prepare_selected_birth<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    selection: BirthPointSelection,
    seconds_from_clock: bool,
    warning: LocationWarning<'_>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    if selection.perspective() != Some(data.perspective_type) {
        return Err(KerykeionError::InvalidConfiguration(
            "birth point selection requires the same perspective as the birth data".into(),
        )
        .into());
    }
    prepare_subject_birth_with_points(
        data,
        transport,
        paths,
        None,
        resolve::BirthPoints::Selected(selection),
        seconds_from_clock,
        warning,
    )
}

fn prepare_subject_birth_with_points<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: EnvironmentLookup<'_>,
    points: resolve::BirthPoints<'_>,
    seconds_from_clock: bool,
    warning: LocationWarning<'_>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    let (config, location) = resolve_birth_inputs(data, transport, getenv, warning)?;
    let civil_time_is_complete = !seconds_from_clock
        && data.year.is_some()
        && data.month.is_some()
        && data.day.is_some()
        && data.hour.is_some()
        && data.minute.is_some();
    let request = if civil_time_is_complete {
        // Resolve supplied civil fields without filling them from a clock.
        resolve::resolve_complete_source_host_with_points(data, config, location, paths, points)?
    } else {
        // Missing components come from one clock sample in the subject's zone.
        resolve::resolve_request_with_facade_points(
            data,
            &config,
            &location,
            paths,
            points,
            seconds_from_clock,
        )?
    };
    Ok(super::PreparedSubject::from_complete_request(request))
}

/// Share complete-input preparation between typed calculation and bindings.
fn prepare_complete_civil_using<T: GeonamesTransport + ?Sized>(
    data: &BirthData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    source_datetime: bool,
    getenv: EnvironmentLookup<'_>,
) -> std::result::Result<super::PreparedSubject, HostSubjectError> {
    let (config, location) = resolve_birth_inputs(data, transport, getenv, None)?;
    let request = if source_datetime {
        resolve::resolve_complete_source_host(data, config, location, paths)?
    } else {
        resolve::resolve_complete_host(data, config, location, paths)?
    };
    Ok(super::PreparedSubject::from_complete_request(request))
}

// ---------------------------------------------------------------------------
// ISO-UTC and current-moment constructors
// ---------------------------------------------------------------------------

/// Create a subject from an ISO-8601 UTC instant, offline.
///
/// The `from_iso_utc_time` counterpart over [`SealedTransport`]: `online`
/// is refused explicitly (like [`create_subject`]); the instant converts to
/// the `tz_str` wall clock and casts through the shared birth-data path.
pub fn create_subject_from_iso_utc<B: EphemerisBackend + ?Sized>(
    backend: &B,
    data: &IsoUtcData,
) -> Result<Subject> {
    if data.birth.online {
        return Err(KerykeionError::UnsupportedCapability {
            operation: "online GeoNames location lookup".to_owned(),
            reason: "the offline entry point performs no network lookup; use create_subject_from_iso_utc_with_transport with a GeonamesTransport".to_owned(),
        });
    }
    create_subject_from_iso_utc_with_transport(backend, data, &SealedTransport)
}

/// Create a subject from an ISO-8601 UTC instant, resolving missing
/// coordinates through `transport` when `data.birth.online` is set.
///
/// Mirrors `from_iso_utc_time`: the instant parses with the pin's wrap
/// (malformed input fails with its invalid-timestamp text), missing
/// coordinates resolve under the ISO lookup rules
/// ([`crate::subjects::location::resolve_iso_online_location`]), the wall clock renders through the shared
/// host-TZif UTC/longitude-LMT policy, and the cast runs with the
/// pre-resolved offset ([`BirthData::lmt_offset_seconds`]) — never a wall
/// re-localization. The 2-second round-trip guard
/// ([`check_iso_round_trip`]) closes the factory. Host paths are read after
/// location; the selected reader survives the unchanged birth-prefix clock and
/// validation stages, without reopening the file or using an embedded fallback.
///
/// # Errors
///
/// Malformed instants and unrepresentable conversions fail with the pin's
/// texts; lookup failures surface as [`KerykeionError::NetworkError`];
/// everything downstream behaves like [`create_subject_with_transport`].
pub fn create_subject_from_iso_utc_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &IsoUtcData,
    transport: &T,
) -> Result<Subject> {
    create_iso_default_using(
        backend,
        data,
        transport,
        crate::foundation::host_timezone::HostTimezonePaths::from_environment,
        chrono::Utc::now,
    )
}

/// Preserve the default ISO graph while selecting lazy invocation primitives.
///
/// Parsing/key/location/conversion precede the birth constructor's clock. UTC
/// capacity is checked inside conversion, after location and zone resolution. The
/// path provider runs once after location. The selected reader is retained
/// through the unchanged birth clock/validation prefix and exact-offset cast.
/// Existing input, conversion, birth/backend and round-trip errors propagate.
pub(super) fn create_iso_default_using<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &IsoUtcData,
    transport: &T,
    paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
    birth_clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> Result<Subject> {
    let parsed = parse_iso_utc_fields(&data.iso_utc_time)?;
    let tz_str = iso_subject_key(data);
    let resolved = iso_subject_location(data, transport, None, None)?;
    let prepared = crate::foundation::time::iso_local::host_parsed(
        &data.iso_utc_time,
        &tz_str,
        &parsed,
        resolved.lng,
        &paths(),
    )
    .map_err(resolve::default_host_error)?;
    let utc = prepared.moment.with_timezone(&chrono::Utc);
    let zone = prepared.zone;
    let birth = iso_subject_birth(
        data,
        &tz_str,
        resolved,
        prepared.moment,
        prepared.daylight,
        prepared.offset,
    );
    let subject = create_subject_with_services_using(
        backend,
        &birth,
        transport,
        birth_clock,
        None,
        Some(zone),
        None,
    )?;
    check_iso_round_trip(subject.julian_day, &utc, &data.iso_utc_time, &tz_str)?;
    Ok(subject)
}

/// Failure from checked host ISO preparation or the existing subject executor.
///
/// Timezone failures retain the selected TZif path and original IO/data cause;
/// subject failures keep the existing validation, backend or round-trip error.
/// No alternate database, parser or engine is attempted.
#[derive(Debug)]
pub enum HostIsoSubjectError {
    /// ISO parsing, location, validation, calculation or round-trip failure.
    Subject(KerykeionError),
    /// Existing checked host conversion failed with its original cause.
    Timezone(crate::foundation::time::iso_local::HostPreparationError),
}

impl std::fmt::Display for HostIsoSubjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Subject(error) => error.fmt(f),
            Self::Timezone(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for HostIsoSubjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Subject(error) => Some(error),
            Self::Timezone(error) => Some(error),
        }
    }
}

impl From<KerykeionError> for HostIsoSubjectError {
    fn from(error: KerykeionError) -> Self {
        Self::Subject(error)
    }
}

impl From<crate::foundation::time::iso_local::HostPreparationError> for HostIsoSubjectError {
    fn from(error: crate::foundation::time::iso_local::HostPreparationError) -> Self {
        Self::Timezone(error)
    }
}

impl HostIsoSubjectError {
    /// Project to the existing CLI/core error categories without another lookup.
    ///
    /// This consuming compatibility projection loses detailed reader causes;
    /// checked Rust callers retain them by inspecting this error instead. The
    /// CLI preserves existing lookup text/exit policy; full Python traceback
    /// representation is a separate boundary requirement.
    pub fn into_kerykeion_error(self) -> KerykeionError {
        match self {
            Self::Subject(error) => error,
            Self::Timezone(error) => error.into_kerykeion_error(),
        }
    }
}

/// Create one ISO subject using explicitly configured host TZif paths.
///
/// Parses the shared ISO grammar without projecting its civil/offset fields,
/// resolves coordinates before reading the zone, then checks UTC capacity in the
/// existing UTC/LMT conversion policy. The resulting whole-second offset
/// goes directly to PreparedSubject; calculation performs no second timezone
/// lookup. The original input is unchanged. Exact-offset preparation preserves
/// both fold instants; no boolean wall re-localization or embedded fallback runs.
///
/// The caller owns path/environment capture and forwarding ignored-relative
/// diagnostics, including on failure. This configured API remains clock-free;
/// the default ISO constructor also executes its birth-clock stage. Transport
/// is the existing
/// location service; Python cache/ZoneInfo constructor identity is outside this
/// standalone API. Source datetime's local year domain remains 1 through 9999.
///
/// # Errors
///
/// HostIsoSubjectError retains parsing/location, checked TZif/conversion,
/// existing subject validation/backend and 2-second round-trip failures. No
/// calculation runs after a preparation failure and no failure changes data.
pub fn create_subject_from_iso_utc_host_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, HostIsoSubjectError> {
    create_iso_host_using(backend, data, transport, paths, None)
}

/// Create the same checked ISO subject with an explicit lazy location environment.
///
/// ISO parse/key selection still precede location; only its existing credential
/// and cache defaults read the supplied service. Explicit coordinate/location
/// paths keep their current non-reading behavior. Clock and calendar policy are
/// unchanged, and no process environment is mutated or used after explicit misses.
///
/// # Errors
///
/// The same parse/location/TZif/prepared-executor and round-trip failures as
/// [`create_subject_from_iso_utc_host_with_transport`].
pub fn create_subject_from_iso_utc_host_with_transport_and_environment<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<Subject, HostIsoSubjectError> {
    create_iso_host_using(backend, data, transport, paths, Some(getenv))
}

/// Preserve one ISO stage graph while selecting only an optional environment.
fn create_iso_host_using<B: EphemerisBackend + ?Sized, T: GeonamesTransport + ?Sized>(
    backend: &B,
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: EnvironmentLookup<'_>,
) -> std::result::Result<Subject, HostIsoSubjectError> {
    let prepared = prepare_iso_host_using(data, transport, paths, getenv, None)?;
    let subject =
        super::PreparedSubject::from_civil_offset(&prepared.birth, prepared.offset_seconds)?
            .calculate(backend)
            .result?;
    check_iso_round_trip(
        subject.julian_day,
        &prepared.expected_utc,
        &data.iso_utc_time,
        &prepared.timezone,
    )?;
    Ok(subject)
}

/// Complete ISO civil input and the unchanged post-calculation guard operands.
pub struct CompleteIsoBirth {
    /// Civil birth components, resolved coordinates and original chart options.
    pub birth: BirthData,
    /// Parsed UTC instant before subsecond truncation in the round-trip guard.
    pub expected_utc: chrono::DateTime<chrono::Utc>,
    /// Resolved offset in whole seconds east of UTC.
    pub offset_seconds: i32,
    /// Exact selected timezone label for the round-trip diagnostic.
    pub timezone: String,
}

/// Resolve an ISO instant and location into complete civil birth input.
///
/// The existing ISO parser, coordinate resolver and configured host TZif/LMT
/// conversion run once in that order. The result retains whole-second civil
/// fields and their exact offset, together with the parsed UTC instant and
/// selected timezone for [`check_iso_round_trip`] after calculation. No backend
/// calculation, chart-option validation or public model construction runs here.
///
/// # Errors
///
/// Returns the same parse, location and timezone failures as
/// [`create_subject_from_iso_utc_host_with_transport`], without replacing their
/// causes. The caller must use the shared round-trip check after calculation.
pub fn prepare_complete_iso_host_with_transport<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<CompleteIsoBirth, HostIsoSubjectError> {
    prepare_iso_host_using(data, transport, paths, None, None)
}

/// Prepare ISO civil input using the caller's GeoNames warning sink.
///
/// The sink receives the default-credential advisory once, before lookup,
/// when the request needs a lookup and warnings are enabled. All other
/// behavior follows [`prepare_complete_iso_host_with_transport`].
///
/// # Errors
///
/// The same preparation errors and any error returned by the warning sink.
/// A sink error stops preparation before the lookup.
pub fn prepare_complete_iso_host_with_transport_and_warning<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    warning: &dyn Fn(&str) -> Result<()>,
) -> std::result::Result<CompleteIsoBirth, HostIsoSubjectError> {
    prepare_iso_host_using(data, transport, paths, None, Some(warning))
}

/// Resolve the same ISO prefix with an invocation-owned environment provider.
///
/// Parsing, location credentials/cache, selected TZif conversion and retained
/// offset have the same units and ordering as
/// [`prepare_complete_iso_host_with_transport`]. The callback is read only by
/// its existing location stages; a missing value does not consult process
/// environment. No backend calculation or chart validation runs here.
///
/// # Errors
///
/// The same checked parsing/location/timezone causes as the ordinary preparation
/// entry. After calculation the caller must apply the shared ISO round-trip
/// guard with the returned UTC instant and timezone; no failure retries data.
pub fn prepare_complete_iso_host_with_transport_and_environment<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<CompleteIsoBirth, HostIsoSubjectError> {
    prepare_iso_host_using(data, transport, paths, Some(getenv), None)
}

/// Share the unchanged ISO preparation prefix with typed adapter consumers.
fn prepare_iso_host_using<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    getenv: EnvironmentLookup<'_>,
    warning: LocationWarning<'_>,
) -> std::result::Result<CompleteIsoBirth, HostIsoSubjectError> {
    let parsed = parse_iso_utc_fields(&data.iso_utc_time)?;
    let key = iso_subject_key(data);
    let resolved = iso_subject_location(data, transport, getenv, warning)?;
    let prepared = crate::foundation::time::iso_local::host_parsed(
        &data.iso_utc_time,
        &key,
        &parsed,
        resolved.lng,
        paths,
    )?;
    let utc = prepared.moment.with_timezone(&chrono::Utc);
    let offset = prepared.moment.offset().local_minus_utc();
    let birth = iso_subject_birth(
        data,
        &key,
        resolved,
        prepared.moment,
        prepared.daylight,
        prepared.offset,
    );
    Ok(CompleteIsoBirth {
        birth,
        expected_utc: utc,
        offset_seconds: offset,
        timezone: key,
    })
}

/// Select the unchanged ISO default label before location/zone resolution.
/// No validation, environment or timezone lookup is performed here.
fn iso_subject_key(data: &IsoUtcData) -> String {
    data.birth
        .tz_str
        .clone()
        .unwrap_or_else(|| "Etc/GMT".to_owned())
}

/// Resolve ISO coordinates/labels through the existing location owner.
/// Explicit coordinates skip transport; its original errors precede zone IO.
fn iso_subject_location<T: GeonamesTransport + ?Sized>(
    data: &IsoUtcData,
    transport: &T,
    getenv: EnvironmentLookup<'_>,
    warning: LocationWarning<'_>,
) -> Result<crate::subjects::location::IsoResolvedLocation> {
    let request = IsoLocationLookup {
        city: data.birth.city.as_deref(),
        nation: data.birth.nation.as_deref(),
        lng: data.birth.lng,
        lat: data.birth.lat,
        online: data.birth.online,
        geonames_username: data.birth.geonames_username.as_deref(),
        suppress_geonames_warning: data.birth.suppress_geonames_warning,
        cache_name: None,
    };
    crate::subjects::location::resolve_iso_online_location_with_services(
        request, transport, getenv, warning,
    )
}

/// Fill the shared ISO birth suffix from already-resolved civil fields.
/// Whole-second fields/offset, original options and location labels are retained;
/// no parser, lookup, default clock, validation or numerical calculation runs.
fn iso_subject_birth(
    data: &IsoUtcData,
    key: &str,
    resolved: crate::subjects::location::IsoResolvedLocation,
    wall: chrono::DateTime<chrono::FixedOffset>,
    daylight: Option<bool>,
    offset: Option<i32>,
) -> BirthData {
    let mut birth = data.birth.clone();
    super::preparation::civil_components::apply_civil(
        &mut birth,
        super::preparation::civil_components::civil_suffix(&wall),
    );
    birth.is_dst = daylight;
    birth.lmt_offset_seconds = offset;
    birth.online = false;
    birth.city = Some(resolved.city);
    birth.nation = Some(resolved.nation);
    birth.lng = Some(resolved.lng);
    birth.lat = Some(resolved.lat);
    birth.tz_str = Some(key.to_owned());
    birth
}

/// Create a subject for the current moment, offline.
///
/// The `from_current_time` counterpart over [`SealedTransport`]: with a
/// complete offline location no lookup runs (like [`create_subject`]);
/// anything missing is refused explicitly.
pub fn create_subject_from_current_time<B: EphemerisBackend + ?Sized>(
    backend: &B,
    data: &CurrentData,
) -> Result<Subject> {
    create_subject_from_current_time_with_transport(backend, data, &SealedTransport)
}

/// Create a subject for the current moment, with the online pre-fetch.
///
/// Mirrors `from_current_time`: without an explicit timezone the target
/// zone (and missing coordinates) resolve *before* the instant is read
/// ([`crate::subjects::location::resolve_current_tz_capture`]); the instant then renders in that zone
/// and casts with `is_dst = None` plus the exact converted offset
/// ([`BirthData::lmt_offset_seconds`]) — never a fold re-detection. The
/// pin reads the system clock; `data.now_utc` overrides it for
/// deterministic tests.
///
/// An offline capture without a timezone fails at the shared offline
/// refusal, like the pin. `online` passes through to the birth-data path,
/// which performs no second lookup once the capture completed.
///
/// # Errors
///
/// Like [`create_subject_from_iso_utc_with_transport`]. Host paths are selected
/// after the current instant; missing/invalid keys retain UnknownTimezone and
/// selected IO/TZif errors remain data failures. The original downstream birth
/// clock/validation stages still run using that retained reader. Plain current
/// conversion adds no ISO local-year guard or longitude-LMT replacement.
pub fn create_subject_from_current_time_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
) -> Result<Subject> {
    create_current_default_using(
        backend,
        data,
        transport,
        crate::foundation::host_timezone::HostTimezonePaths::from_environment,
        chrono::Utc::now,
        chrono::Utc::now,
    )
}

/// Preserve the default current graph with separate selected and birth clocks.
///
/// Current location capture precedes the selected clock, bypassed by now_utc;
/// conversion precedes the unchanged birth prefix and its own clock stage.
/// The path provider runs after the selected clock, and its reader survives the
/// downstream birth clock. Conversion is plain UTC-to-zone, without ISO's LMT
/// replacement/local-year guard. Original location, conversion and birth/backend
/// errors propagate without a second calculation or selected-file lookup.
pub(super) fn create_current_default_using<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
    paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
    selected_clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    birth_clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> Result<Subject> {
    let capture = current_subject_capture(data, transport)?;
    let now_utc = data.now_utc.unwrap_or_else(selected_clock);
    let (wall, offset_seconds, zone) = match capture.tz_str.as_deref() {
        Some(key) => {
            let zone = paths()
                .resolve(key)
                .map(std::sync::Arc::new)
                .map_err(|cause| {
                    resolve::default_host_error(
                        crate::foundation::time::iso_local::HostPreparationError::Lookup {
                            key: key.to_owned(),
                            cause,
                        },
                    )
                })?;
            let local = zone.civil_at(now_utc).map_err(|cause| {
                resolve::default_host_error(
                    crate::foundation::time::iso_local::HostPreparationError::Data {
                        key: key.to_owned(),
                        cause,
                    },
                )
            })?;
            (
                local.datetime.naive_local(),
                Some(local.datetime.offset().local_minus_utc()),
                Some(zone),
            )
        }
        None => (current_local_wall()?, None, None),
    };
    let birth = current_subject_birth(data, capture, wall, offset_seconds);
    create_subject_with_services_using(backend, &birth, transport, birth_clock, None, zone, None)
}

/// Create a current subject with explicitly configured TZif paths and transport.
///
/// The existing location capture precedes the selected UTC clock. With a
/// captured timezone, `now_utc` overrides the system UTC clock without reading
/// it. Input without a key uses the local-naive host clock instead. One host lookup converts
/// directly to local civil time and retains its whole-second offset. Unlike the
/// ISO route, current conversion does not replace a historical LMT offset with
/// longitude. Birth seconds/configuration/location validation and the existing
/// prepared executor follow conversion; a supplied offset avoids re-localization
/// and a second zone lookup. Original date/seconds/is_dst inputs are replaced.
/// Caller owns path/environment diagnostics. The default current constructor
/// separately retains its downstream birth-clock stage.
///
/// # Errors
///
/// Online locations use the existing capture/transport owner; missing offline
/// coordinates retain birth validation. Offline input without a timezone uses
/// the existing local-naive host clock. Clock, key/IO/TZif/data,
/// local year outside 1 through 9999, validation and backend errors retain their
/// checked causes. No failed stage retries another database or clock.
pub fn create_subject_from_current_time_host_with_transport<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<Subject, HostSubjectError> {
    create_subject_from_current_time_host_with_transport_and_clock(
        backend,
        data,
        transport,
        paths,
        chrono::Utc::now,
    )
}

/// Execute the checked current-subject owner with a lazy explicit UTC clock.
///
/// Location capture remains before sampling, and CurrentData.now_utc bypasses
/// the callback. The same host conversion retains whole-second local fields
/// and offset for the existing prepared executor; no second clock, timezone or
/// numerical policy is introduced.
///
/// # Errors
///
/// The same location and checked preparation/backend failures as
/// [`create_subject_from_current_time_host_with_transport`].
pub fn create_subject_from_current_time_host_with_transport_and_clock<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> std::result::Result<Subject, HostSubjectError> {
    create_current_host_using(backend, data, transport, paths, clock, None)
}

/// Create a checked current subject with lazy clock and location environment.
/// Existing location capture precedes the selected clock and timezone lookup;
/// the resulting real fields enter the same complete civil executor. An explicit
/// environment miss is final. No second lookup/calculation or embedded fallback runs.
///
/// # Errors
/// Location, host lookup/data/conversion and calculation causes remain checked,
/// as in [`create_subject_from_current_time_host_with_transport_and_clock`].
pub fn create_subject_from_current_time_host_with_transport_and_services<
    B: EphemerisBackend + ?Sized,
    T: GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<Subject, HostSubjectError> {
    create_current_host_using(backend, data, transport, paths, clock, Some(getenv))
}

/// Compose the same checked current preparation and Source civil executor once.
/// Optional primitives remain lazy in the existing location/clock owners; errors
/// preserve their owned causes and no live model is serialized or reconstructed.
fn create_current_host_using<B: EphemerisBackend + ?Sized, T: GeonamesTransport + ?Sized>(
    backend: &B,
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: EnvironmentLookup<'_>,
) -> std::result::Result<Subject, HostSubjectError> {
    let birth = current_host_birth_using(data, transport, paths, || Ok(clock()), getenv, None)?;
    create_complete_civil_using(backend, &birth, transport, paths, true, getenv)
}

/// Prepare current civil fields through the existing location and host owners.
///
/// Shares the current constructor's capture, selected UTC clock, one TZif reading
/// and plain local conversion. Original options survive and the observed offset
/// is retained for subsequent checked preparation, with no second clock or zone
/// lookup. This backend-free stage lets consumers materialize the current moment
/// independently of later calculation; it performs no birth/config/backend validation.
/// Whole-second fields, CE 1 through 9999 and CurrentData's optional injection have
/// the same domain as the current constructor. Caller owns path diagnostics.
///
/// # Errors
///
/// Same location and checked lookup/data/range errors as
/// [`create_subject_from_current_time_host_with_transport`]. No fallback is tried.
pub fn prepare_complete_current_host_with_transport<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<BirthData, HostSubjectError> {
    prepare_complete_current_host_with_transport_and_clock(data, transport, paths, chrono::Utc::now)
}

/// Prepare current civil input using the caller's GeoNames warning sink.
///
/// The sink receives the default-credential advisory once, before lookup,
/// when the request needs a lookup and warnings are enabled. All other
/// behavior follows [`prepare_complete_current_host_with_transport`].
///
/// # Errors
///
/// The same preparation errors and any error returned by the warning sink.
/// A sink error stops preparation before the lookup.
pub fn prepare_complete_current_host_with_transport_and_warning<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    warning: &dyn Fn(&str) -> Result<()>,
) -> std::result::Result<BirthData, HostSubjectError> {
    current_host_birth_using(
        data,
        transport,
        paths,
        || Ok(chrono::Utc::now()),
        None,
        Some(warning),
    )
}

/// Prepare current civil fields with one explicit lazy native UTC clock.
///
/// The existing location capture precedes this callback, and an explicit
/// CurrentData.now_utc never calls it. The selected host timezone and whole-
/// second projection remain the existing owner's work, without eager sampling.
///
/// # Errors
///
/// The same location, timezone/data and year-range errors as
/// [`prepare_complete_current_host_with_transport`], in the same order.
pub fn prepare_complete_current_host_with_transport_and_clock<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> std::result::Result<BirthData, HostSubjectError> {
    current_host_birth(data, transport, paths, || Ok(clock()))
}

/// Prepare the same current civil suffix with invocation-owned environment reads.
///
/// Location capture still precedes the selected UTC clock and one host lookup.
/// Explicit environment misses do not consult process values. This is the same
/// backend-free stage as the clock variant; options remain unvalidated until the
/// consuming birth owner. No offset, calendar or location policy is duplicated.
///
/// # Errors
/// Original location, clock-independent host lookup/data and local-year errors
/// retain their checked causes, in the same order as the current constructor.
pub fn prepare_complete_current_host_with_transport_and_services<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<BirthData, HostSubjectError> {
    current_host_birth_using(data, transport, paths, || Ok(clock()), Some(getenv), None)
}

/// Reuse the current factory's location capture before any selected clock read.
/// Explicit zone/offline requests remain value-only; online lookup stays in the
/// existing location service, with its unchanged credentials/cache/error order.
fn current_subject_capture<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
) -> Result<crate::subjects::location::CurrentTzCapture> {
    current_subject_capture_using(data, transport, None, None)
}

/// Capture one current location with an optional invocation-owned environment.
/// The existing location owner retains truth/default/cache/transport ordering;
/// this adapter adds no field preparation, clock, timezone or backend operation.
fn current_subject_capture_using<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    getenv: EnvironmentLookup<'_>,
    warning: LocationWarning<'_>,
) -> Result<crate::subjects::location::CurrentTzCapture> {
    let request = LocationLookup {
        city: data.birth.city.as_deref(),
        nation: data.birth.nation.as_deref(),
        lng: data.birth.lng,
        lat: data.birth.lat,
        tz_str: data.birth.tz_str.as_deref(),
        online: data.birth.online,
        geonames_username: data.birth.geonames_username.as_deref(),
        cache_expire_after_days: data
            .birth
            .cache_expire_after_days
            .unwrap_or(DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
        suppress_geonames_warning: data.birth.suppress_geonames_warning,
        cache_name: None,
    };
    crate::subjects::location::resolve_current_tz_capture_with_services(
        request, transport, getenv, warning,
    )
}

/// Read a fresh current instant through the implicit system-local wall service.
/// This clock remains separate from the selected or injected subject instant;
/// no named-zone lookup, configuration change or backend IO is performed.
fn current_local_wall() -> Result<chrono::NaiveDateTime> {
    current_local_wall_at(chrono::Utc::now())
}

/// Retain the original fractional second while projecting native civil fields.
/// The timestamp encoding below is only a Gregorian wall coordinate, never a
/// replacement UTC reading or a timezone selection.
fn current_local_wall_at(instant: chrono::DateTime<chrono::Utc>) -> Result<chrono::NaiveDateTime> {
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Ok(instant.with_timezone(&chrono::Local).naive_local())
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let wall_seconds = crate::platform::local_time::local_wall_at(instant.timestamp())
            .map_err(|error| KerykeionError::InvalidDateTime(error.to_string()))?;
        chrono::DateTime::from_timestamp(wall_seconds, instant.timestamp_subsec_nanos())
            .map(|wall| wall.naive_utc())
            .ok_or_else(|| {
                KerykeionError::InvalidDateTime(
                    "system-local clock is outside the supported civil range".into(),
                )
            })
    }
}

/// Prepare only the current civil birth suffix over the selected clock service.
/// With a captured timezone, the injectable clock is called once only when no
/// instant was supplied, after location capture and before host lookup.
/// Whole-second source fields discard
/// subseconds; timezone causes/range failures precede birth validation.
fn current_host_birth<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> Result<chrono::DateTime<chrono::Utc>>,
) -> std::result::Result<BirthData, HostSubjectError> {
    current_host_birth_using(data, transport, paths, clock, None, None)
}

/// Prepare current civil fields with the existing optional location capture.
/// Capture/transport precedes the selected clock. A captured key uses one host
/// reader. Offline input without a key uses the existing local-naive host clock
/// primitive, never a UTC replacement. Calendar year, whole seconds and offset
/// policy are shared with the existing owner.
fn current_host_birth_using<T: GeonamesTransport + ?Sized>(
    data: &CurrentData,
    transport: &T,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    clock: impl FnOnce() -> Result<chrono::DateTime<chrono::Utc>>,
    getenv: EnvironmentLookup<'_>,
    warning: LocationWarning<'_>,
) -> std::result::Result<BirthData, HostSubjectError> {
    use crate::foundation::time::iso_local::HostPreparationError;
    use chrono::Datelike;
    let capture = current_subject_capture_using(data, transport, getenv, warning)?;
    let Some(key) = capture.tz_str.as_deref() else {
        return Ok(current_subject_birth(
            data,
            capture,
            current_local_wall()?,
            None,
        ));
    };
    let now = match data.now_utc {
        Some(now) => now,
        None => clock()?,
    };
    let zone = paths
        .resolve(key)
        .map_err(|cause| HostPreparationError::Lookup {
            key: key.to_owned(),
            cause,
        })?;
    let local = zone
        .civil_at(now)
        .map_err(|cause| HostPreparationError::Data {
            key: key.to_owned(),
            cause,
        })?;
    if !(1..=9999).contains(&local.datetime.year()) {
        return Err(HostPreparationError::Data {
            key: key.to_owned(),
            cause: crate::foundation::host_timezone::HostTimezoneError::InvalidData(
                "date value out of range".into(),
            ),
        }
        .into());
    }
    let offset = local.datetime.offset().local_minus_utc();
    Ok(current_subject_birth(
        data,
        capture,
        local.datetime.naive_local(),
        Some(offset),
    ))
}

/// Fill the shared current birth suffix with already-observed civil values.
/// Source field order, optional captured location overrides and original options
/// survive; no lookup, clock, validation, calendar or calculation is performed.
fn current_subject_birth(
    data: &CurrentData,
    capture: crate::subjects::location::CurrentTzCapture,
    wall: chrono::NaiveDateTime,
    offset: Option<i32>,
) -> BirthData {
    let mut birth = data.birth.clone();
    super::preparation::civil_components::apply_civil(
        &mut birth,
        super::preparation::civil_components::civil_suffix(&wall),
    );
    birth.is_dst = None;
    birth.lmt_offset_seconds = offset;
    if let Some(tz) = capture.tz_str {
        birth.tz_str = Some(tz);
    }
    if let Some(lat) = capture.lat {
        birth.lat = Some(lat);
    }
    if let Some(lng) = capture.lng {
        birth.lng = Some(lng);
    }
    if let Some(username) = capture.geonames_username {
        birth.geonames_username = Some(username);
    }
    birth
}

struct BirthLocationServices<'a, 'producer> {
    getenv: EnvironmentLookup<'a>,
    zone: Option<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
    producer: Option<&'producer mut dyn SubjectProducer>,
}

/// Cast the subject once the location is resolved.
///
/// Shared by [`create_subject`] (offline) and
/// [`create_subject_with_transport`] (online-capable): configuration was
/// validated and `location` prepared by the caller.
///
/// Missing date/time components default to the current moment rendered in
/// the subject's own timezone (the `from_current_time` rule — the host
/// wall clock read in the target zone would shift the moment by the
/// inter-zone offset). After point selection, one clock sample and one host
/// timezone lookup, components are range-gated (same trailing sentence as the
/// pin's refusal; the component is named here where the pin echoes the datetime
/// error), then years below 1 take the
/// Julian-calendar/longitude-LMT BCE branch and all others the zone-aware
/// CE branch (conversions owned by [`crate::foundation::time`]). The pipeline runs
/// houses, sect (before planets: the Arabic-Part day/night choice needs
/// it), planets, derived points and stars, then the optional enrichments —
/// the pin's order.
fn create_subject_from_location<B: EphemerisBackend + ?Sized>(
    backend: &B,
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    clock: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
    services: BirthLocationServices<'_, '_>,
) -> Result<Subject> {
    let BirthLocationServices {
        getenv,
        zone,
        producer,
    } = services;
    // The adapter owns trace isolation/restoration, including nested stars
    // and error exits. Engines without a channel retain their existing path.
    let _trace_scope = backend.begin_trace_scope();
    let request = if let Some(zone) = zone {
        resolve::resolve_request_with_retained_zone(
            data,
            config,
            location,
            data.lmt_offset_seconds,
            clock,
            zone,
        )
    } else {
        match getenv {
            Some(getenv) => resolve::resolve_request_with_paths(
                data,
                config,
                location,
                data.lmt_offset_seconds,
                clock,
                || {
                    let value = getenv("PYTHONTZPATH");
                    crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
                        value.as_deref().map(std::ffi::OsStr::new),
                    )
                },
            ),
            None => {
                resolve::resolve_request(data, config, location, data.lmt_offset_seconds, clock)
            }
        }
    }?;
    let outcome = if let Some(producer) = producer {
        // Same default executor and numerical operations, with the caller's
        // existing synchronous hook protocol attached before geometry begins.
        let mut observer = |_: &super::CalculationEffect| Ok(());
        let mut magnitude_reader = |_: &str, native| Ok(native);
        pipeline::execute_configured(
            backend,
            request,
            pipeline::Execution::new(&mut observer, &mut magnitude_reader)
                .with_producers(Some(producer)),
        )
    } else {
        pipeline::execute(backend, request)
    };
    // Legacy Rust projection intentionally adds no warnings or public fields.
    // The richer request-local evidence is retained by the executor even on
    // failure; compatibility ingress can project it separately.
    let _effects = outcome.effects;
    outcome.result
}

#[cfg(test)]
mod current_host_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn implicit_host_wall_keeps_the_original_nanoseconds() {
        use chrono::Timelike;
        let instant = "2023-10-29T01:30:17.123456789Z".parse().unwrap();
        assert_eq!(
            current_local_wall_at(instant).unwrap().nanosecond(),
            123_456_789
        );
    }

    #[test]
    fn implicit_host_wall_does_not_select_a_named_zone_or_injected_clock() {
        let mut data = data();
        data.birth.tz_str = None;
        data.birth.online = false;
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        let birth = current_host_birth(&data, &SealedTransport, &paths, || {
            panic!("implicit host wall must retain its separate clock read")
        })
        .unwrap();
        assert_eq!(birth.tz_str, None);
        assert_eq!(birth.lmt_offset_seconds, None);
        assert!(birth.year.is_some() && birth.month.is_some() && birth.day.is_some());
    }

    fn data() -> CurrentData {
        CurrentData {
            birth: BirthData {
                lat: Some(41.9),
                lng: Some(12.5),
                tz_str: Some("Missing/Zone".into()),
                ..BirthData::default()
            },
            now_utc: None,
        }
    }

    #[test]
    fn selected_clock_error_precedes_zone_and_injected_instant_reads_no_clock() {
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        let calls = Cell::new(0);
        let error = current_host_birth(&data(), &SealedTransport, &paths, || {
            calls.set(calls.get() + 1);
            Err(KerykeionError::InvalidDateTime(
                "injected clock failed".into(),
            ))
        })
        .unwrap_err();
        assert!(
            matches!(error, HostSubjectError::Subject(KerykeionError::InvalidDateTime(ref text)) if text == "injected clock failed")
        );
        assert_eq!(calls.get(), 1);
        let mut injected = data();
        injected.now_utc = Some("2023-10-29T00:30:00Z".parse().unwrap());
        assert!(matches!(
            current_host_birth(&injected, &SealedTransport, &paths, || panic!(
                "clock must remain unread"
            )),
            Err(HostSubjectError::Timezone(_))
        ));
    }

    #[test]
    fn selected_clock_runs_once_and_suffix_keeps_source_whole_seconds() {
        let mut data = data();
        data.birth.tz_str = Some("Europe/Rome".into());
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new("/usr/share/zoneinfo"),
        ));
        let calls = Cell::new(0);
        let birth = current_host_birth(&data, &SealedTransport, &paths, || {
            calls.set(calls.get() + 1);
            Ok("2023-10-29T01:30:17.999999999Z".parse().unwrap())
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(birth.hour, Some(2));
        assert_eq!(birth.seconds, 17);
        assert_eq!(birth.is_dst, None);
        assert_eq!(birth.lmt_offset_seconds, Some(3600));
    }
}
