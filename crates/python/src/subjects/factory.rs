//! Typed public birth-factory boundary; Core owns preparation and calculation.

mod relocated;

use kerykeion_core::backend::session::configuration::SessionScope;
use kerykeion_core::subjects::location::{
    GeonamesTransport, HttpGeonamesTransport, SealedTransport,
};
use kerykeion_core::subjects::subject::{BirthPointSelection, CalculationEffect, preparation};
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::convert::{
    birth::BirthArguments, core_error, ephe::CapturedEphe, subject::subject_model,
};
use crate::subject_typed_backend::SubjectBackend;

/// Supply the ordinary HTTP client only for a request that permits lookup.
fn with_location_transport<T>(
    online: bool,
    prepare: impl FnOnce(&dyn GeonamesTransport) -> T,
) -> T {
    if online {
        prepare(&HttpGeonamesTransport::new())
    } else {
        prepare(&SealedTransport)
    }
}

/// Project an already selected Core warning without applying application policy.
fn warning(py: Python<'_>, message: &str) -> kerykeion_core::Result<()> {
    crate::diagnostics::python_logger(py, "kerykeion.astrological_subject.factory")
        .and_then(|logger| logger.call_method1("warning", (message,)))
        .map(|_| ())
        .map_err(SubjectBackend::failure)
}

/// Project an existing calculation decision onto the public logger.
fn effect(
    py: Python<'_>,
    effect: &CalculationEffect,
    engine: kerykeion_core::backend::EngineId,
    star_path: Option<&str>,
) -> kerykeion_core::Result<()> {
    use preparation::effect_warnings::{AYANAMSA_PREFIX, SECT_PREFIX, SECT_SUFFIX};
    let message = match effect {
        CalculationEffect::AssumedDiurnal(cause) => format!("{SECT_PREFIX}{cause}{SECT_SUFFIX}"),
        CalculationEffect::AyanamsaUnavailable(cause) => format!("{AYANAMSA_PREFIX}{cause}"),
        CalculationEffect::FixedStarsIncomplete {
            attempted,
            calculated,
        } => {
            let Some(message) = preparation::effect_warnings::fixed_stars_warning(
                engine,
                *attempted,
                *calculated,
                star_path,
            ) else {
                return Ok(());
            };
            message
        }
    };
    warning(py, &message)
}

/// Build a subject from the complete keyword record supplied by the Python factory.
///
/// Argument conversion precedes provider capture. Core then resolves the civil
/// time and location and calculates the subject with that single provider.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(crate) fn subject_from_birth_data<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments = crate::convert::request::extract_complete::<BirthArguments>(
        py,
        request,
        &[
            "name",
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "city",
            "nation",
            "lng",
            "lat",
            "tz_str",
            "geonames_username",
            "online",
            "zodiac_type",
            "sidereal_mode",
            "houses_system_identifier",
            "perspective_type",
            "cache_expire_after_days",
            "is_dst",
            "altitude",
            "active_points",
            "calculate_lunar_phase",
            "custom_ayanamsa_t0",
            "custom_ayanamsa_ayan_t0",
            "calculate_dignities",
            "calculate_nakshatra",
            "nakshatra_ayanamsa",
            "calculate_gauquelin",
            "calculate_nutation",
            "calculate_local_space",
            "active_fixed_stars",
            "seconds",
            "suppress_geonames_warning",
            "lmt_offset_seconds",
        ],
    )?;
    let captured = CapturedEphe::capture(py)?;
    let (result, calculate_nutation) = birth_result(py, &captured, arguments)?;
    subject_model(py, &result, calculate_nutation)
}

/// Execute explicit birth arguments with a provider captured by the public call.
///
/// Compound native factories reuse the typed Subject without constructing and
/// re-reading an intermediate Python model. The returned flag selects the same
/// canonical nutation projection as the public Subject factory. This helper
/// captures timezone paths once and never reacquires the ephemeris provider.
pub(crate) fn birth_result<'py>(
    py: Python<'py>,
    captured: &CapturedEphe<'py>,
    arguments: BirthArguments,
) -> PyResult<(kerykeion_core::foundation::models::Subject, bool)> {
    let seconds_from_clock = arguments.seconds.is_none();
    let (data, selection) = arguments
        .into_core_with_selection(&mut |message| warning(py, message))
        .map_err(|error| core_error(py, error))?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let result = calculate_result_with_selection(
        py,
        captured,
        &data,
        &paths,
        Some(selection),
        seconds_from_clock,
    )?;
    Ok((result, data.calculate_nutation))
}

/// Public settings captured once before subject preparation.
///
/// This boundary owns typed configuration and any explicit extension callbacks.
/// It performs no astronomy. Field capture follows the public factory's existing
/// order, including conditional nakshatra and fixed-star configuration reads.
struct CapturedSubjectSettings {
    /// Actual native engine, or the existing identity for a supplied provider.
    engine: kerykeion_core::backend::EngineId,
    /// Whether the public model exposes this engine's provenance fields.
    presents_provenance: bool,
    /// Optional public star-resource label used only to present warnings.
    star_path: Option<String>,
    /// Whether either public fixed-star method was explicitly replaced.
    supplied_stars: bool,
}

impl CapturedSubjectSettings {
    /// Read only the documented settings needed by this calculation.
    /// Errors propagate before location resolution or any backend calculation.
    fn capture<'py>(
        py: Python<'py>,
        captured: &CapturedEphe<'py>,
        has_fixed_stars: bool,
    ) -> PyResult<Self> {
        let engine = captured
            .with_native(|backend| kerykeion_core::backend::PositionService::engine(backend))
            .unwrap_or(kerykeion_core::backend::EngineId::Swiss);
        let presents_provenance = engine == kerykeion_core::backend::EngineId::LibEphemeris;
        let star_path = if has_fixed_stars {
            py.import("kerykeion.astrological_subject.factory")?
                .getattr("EPHE_DATA_PATH")?
                .extract::<Option<String>>()?
        } else {
            None
        };
        let supplied_stars = !captured.original("fixstar_ut") || !captured.original("fixstar2_mag");
        Ok(Self {
            engine,
            presents_provenance,
            star_path,
            supplied_stars,
        })
    }
}

/// Resolve input, run the shared Core calculation and return an owned subject.
///
/// # Arguments
///
/// * `py` - Active Python call used for configuration and documented callbacks.
/// * `captured` - Provider already selected once by the public entry point.
/// * `data` - Typed civil/location input and calculation options.
/// * `paths` - Host timezone configuration captured by the calling route.
///
/// # Returns
///
/// The typed subject before conversion into its public Pydantic model. ISO
/// convenience calls apply their existing round-trip guard before that conversion.
///
/// # Errors
///
/// Preserves configuration, preparation, backend and callback failures in their
/// existing order. Optional-body omissions remain Core warnings in the subject.
pub(crate) fn calculate_result<'py>(
    py: Python<'py>,
    captured: &CapturedEphe<'py>,
    data: &kerykeion_core::subjects::subject::BirthData,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> PyResult<kerykeion_core::foundation::models::Subject> {
    calculate_result_with_selection(py, captured, data, paths, None, false)
}

/// Resolve the request with its captured provider, timezone paths and point selection.
fn calculate_result_with_selection<'py>(
    py: Python<'py>,
    captured: &CapturedEphe<'py>,
    data: &kerykeion_core::subjects::subject::BirthData,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
    selection: Option<BirthPointSelection>,
    seconds_from_clock: bool,
) -> PyResult<kerykeion_core::foundation::models::Subject> {
    // Capture public mutable settings before location/timezone preparation.
    let has_fixed_stars = selection.as_ref().map_or_else(
        || {
            data.active_fixed_stars
                .as_ref()
                .is_some_and(|names| !names.is_empty())
        },
        BirthPointSelection::has_fixed_stars,
    );
    let settings = CapturedSubjectSettings::capture(py, captured, has_fixed_stars)?;
    // Resolve and validate inputs once; no ephemeris positions are acquired here.
    let http = data.online.then(HttpGeonamesTransport::new);
    let transport: &dyn GeonamesTransport = match &http {
        Some(http) => http,
        None => &SealedTransport,
    };
    let prepared = match selection {
        Some(selection) => {
            kerykeion_core::subjects::subject::prepare_subject_birth_with_selection_and_warning(
                data,
                transport,
                paths,
                selection,
                seconds_from_clock,
                &|message| warning(py, message),
            )
        }
        None => kerykeion_core::subjects::subject::prepare_subject_birth(
            data,
            transport,
            paths,
            &mut |message| warning(py, message),
        ),
    }
    .map_err(|error| subject_location_error(py, error.into_kerykeion_error()))?;
    let backend = SubjectBackend {
        captured,
        gauquelin: data.calculate_gauquelin,
        nutation: data.calculate_nutation,
        presents_provenance: settings.presents_provenance,
    };
    let _scope = py
        .detach(SessionScope::enter)
        .map_err(|error| core_error(py, error))?;
    let prepared = if !captured.original("julday") || !captured.original("revjul") {
        prepared
            .with_bce_calendar(prepared.civil_second(), &backend)
            .map_err(|error| core_error(py, error))?
    } else {
        prepared
    };
    // The read-only backend and mutable producer share captured configuration;
    // cloning this typed view copies references/flags, never a Python object.
    let mut producer = backend.clone();
    let mut star_reader =
        |_: &str, query: &str, request: &kerykeion_core::backend::PositionRequest| {
            backend.star_sample(query, request)
        };
    let reader: Option<&mut kerykeion_core::subjects::subject::SubjectStarReader<'_>> =
        if settings.supplied_stars {
            Some(&mut star_reader)
        } else {
            None
        };
    // Core owns the single ordered calculation; these adapters only project
    // public callbacks, warnings and typed results at their existing stages.
    let outcome = prepared.calculate_with_execution(
        &backend,
        kerykeion_core::subjects::subject::SubjectExecution::new(
            &mut |decision| effect(py, decision, settings.engine, settings.star_path.as_deref()),
            &mut |_, magnitude| Ok(magnitude),
        )
        .with_star_reader(reader)
        .with_producers(Some(&mut producer)),
    );
    outcome.result.map_err(|error| core_error(py, error))
}

/// Report a non-string timestamp through the same public error as malformed ISO text.
fn iso_timestamp(value: &Bound<'_, PyAny>) -> PyResult<String> {
    use kerykeion_core::foundation::time::iso_preparation::{INVALID_PREFIX, INVALID_SUFFIX};

    let py = value.py();
    value.extract::<String>().map_err(|error| {
        if !error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
            return error;
        }
        let message = format!("{INVALID_PREFIX}{}{INVALID_SUFFIX}", error.value(py));
        crate::canonical::application_error(py, &message, Some(error))
    })
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SubjectFromIsoTypedRequest {
    name: String,
    #[pyo3(from_py_with = iso_timestamp)]
    iso_utc_time: String,
    city: Option<String>,
    nation: Option<String>,
    tz_str: Option<String>,
    online: bool,
    lng: Option<f64>,
    lat: Option<f64>,
    geonames_username: Option<String>,
    zodiac_type: String,
    sidereal_mode: Option<String>,
    houses_system_identifier: String,
    perspective_type: String,
    altitude: Option<f64>,
    active_points: Option<Vec<String>>,
    calculate_lunar_phase: bool,
    suppress_geonames_warning: bool,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
    active_fixed_stars: Option<Vec<String>>,
    calculate_dignities: bool,
    calculate_nakshatra: bool,
    nakshatra_ayanamsa: Option<String>,
    calculate_gauquelin: bool,
    calculate_nutation: bool,
    calculate_local_space: bool,
}

/// Convert an ISO convenience request once and reuse Core preparation/execution.
/// One provider and timezone configuration serve both the preparation and the
/// existing final round-trip guard. No Python factory or helper is called.
#[pyfunction]
#[pyo3(signature = (**request))]
fn subject_from_iso_typed<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SubjectFromIsoTypedRequest {
        name,
        iso_utc_time,
        city,
        nation,
        tz_str,
        online,
        lng,
        lat,
        geonames_username,
        zodiac_type,
        sidereal_mode,
        houses_system_identifier,
        perspective_type,
        altitude,
        active_points,
        calculate_lunar_phase,
        suppress_geonames_warning,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        active_fixed_stars,
        calculate_dignities,
        calculate_nakshatra,
        nakshatra_ayanamsa,
        calculate_gauquelin,
        calculate_nutation,
        calculate_local_space,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "name",
            "iso_utc_time",
            "city",
            "nation",
            "tz_str",
            "online",
            "lng",
            "lat",
            "geonames_username",
            "zodiac_type",
            "sidereal_mode",
            "houses_system_identifier",
            "perspective_type",
            "altitude",
            "active_points",
            "calculate_lunar_phase",
            "suppress_geonames_warning",
            "custom_ayanamsa_t0",
            "custom_ayanamsa_ayan_t0",
            "active_fixed_stars",
            "calculate_dignities",
            "calculate_nakshatra",
            "nakshatra_ayanamsa",
            "calculate_gauquelin",
            "calculate_nutation",
            "calculate_local_space",
        ],
    )?;
    let captured = CapturedEphe::capture(py)?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let arguments = BirthArguments {
        name,
        year: None,
        month: None,
        day: None,
        hour: None,
        minute: None,
        seconds: Some(0),
        city,
        nation,
        lng,
        lat,
        tz_str,
        geonames_username,
        online,
        zodiac_type,
        sidereal_mode,
        houses_system_identifier,
        perspective_type,
        cache_expire_after_days:
            kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        is_dst: None,
        altitude,
        active_points,
        calculate_lunar_phase,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        calculate_dignities,
        calculate_nakshatra,
        nakshatra_ayanamsa,
        calculate_gauquelin,
        calculate_nutation,
        calculate_local_space,
        active_fixed_stars,
        suppress_geonames_warning,
        lmt_offset_seconds: None,
    };
    let request = kerykeion_core::subjects::subject::IsoUtcData {
        birth: arguments.location_data(),
        iso_utc_time,
    };
    let civil = with_location_transport(request.birth.online, |transport| {
        kerykeion_core::subjects::subject::prepare_complete_iso_host_with_transport_and_warning(
            &request,
            transport,
            &paths,
            &|message| warning(py, message),
        )
    })
    .map_err(|error| subject_location_error(py, error.into_kerykeion_error()))?;
    let (data, selection) = arguments
        .with_civil(civil.birth)
        .into_core_with_selection(&mut |message| warning(py, message))
        .map_err(|error| core_error(py, error))?;
    let result =
        calculate_result_with_selection(py, &captured, &data, &paths, Some(selection), false)?;
    kerykeion_core::foundation::time::check_iso_round_trip(
        result.julian_day,
        &civil.expected_utc,
        &request.iso_utc_time,
        &civil.timezone,
    )
    .map_err(|error| core_error(py, error))?;
    subject_model(py, &result, data.calculate_nutation)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SubjectFromCurrentTypedRequest {
    name: String,
    city: Option<String>,
    nation: Option<String>,
    lng: Option<f64>,
    lat: Option<f64>,
    tz_str: Option<String>,
    geonames_username: Option<String>,
    online: bool,
    zodiac_type: String,
    sidereal_mode: Option<String>,
    houses_system_identifier: String,
    perspective_type: String,
    active_points: Option<Vec<String>>,
    calculate_lunar_phase: bool,
    suppress_geonames_warning: bool,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
    altitude: Option<f64>,
    active_fixed_stars: Option<Vec<String>>,
    calculate_dignities: bool,
    calculate_nakshatra: bool,
    nakshatra_ayanamsa: Option<String>,
    calculate_gauquelin: bool,
    calculate_nutation: bool,
    calculate_local_space: bool,
}

/// Resolve the public current moment in Core, then reuse typed birth execution.
/// The same captured provider and timezone paths survive the whole invocation.
#[pyfunction]
#[pyo3(signature = (**request))]
fn subject_from_current_typed<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SubjectFromCurrentTypedRequest {
        name,
        city,
        nation,
        lng,
        lat,
        tz_str,
        geonames_username,
        online,
        zodiac_type,
        sidereal_mode,
        houses_system_identifier,
        perspective_type,
        active_points,
        calculate_lunar_phase,
        suppress_geonames_warning,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        altitude,
        active_fixed_stars,
        calculate_dignities,
        calculate_nakshatra,
        nakshatra_ayanamsa,
        calculate_gauquelin,
        calculate_nutation,
        calculate_local_space,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "name",
            "city",
            "nation",
            "lng",
            "lat",
            "tz_str",
            "geonames_username",
            "online",
            "zodiac_type",
            "sidereal_mode",
            "houses_system_identifier",
            "perspective_type",
            "active_points",
            "calculate_lunar_phase",
            "suppress_geonames_warning",
            "custom_ayanamsa_t0",
            "custom_ayanamsa_ayan_t0",
            "altitude",
            "active_fixed_stars",
            "calculate_dignities",
            "calculate_nakshatra",
            "nakshatra_ayanamsa",
            "calculate_gauquelin",
            "calculate_nutation",
            "calculate_local_space",
        ],
    )?;
    let captured = CapturedEphe::capture(py)?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let arguments = BirthArguments {
        name,
        year: None,
        month: None,
        day: None,
        hour: None,
        minute: None,
        seconds: Some(0),
        city,
        nation,
        lng,
        lat,
        tz_str,
        geonames_username,
        online,
        zodiac_type,
        sidereal_mode,
        houses_system_identifier,
        perspective_type,
        cache_expire_after_days:
            kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        is_dst: None,
        altitude,
        active_points,
        calculate_lunar_phase,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        calculate_dignities,
        calculate_nakshatra,
        nakshatra_ayanamsa,
        calculate_gauquelin,
        calculate_nutation,
        calculate_local_space,
        active_fixed_stars,
        suppress_geonames_warning,
        lmt_offset_seconds: None,
    };
    let request = kerykeion_core::subjects::subject::CurrentData {
        birth: arguments.location_data(),
        now_utc: None,
    };
    let civil = with_location_transport(request.birth.online, |transport| {
        kerykeion_core::subjects::subject::prepare_complete_current_host_with_transport_and_warning(
            &request,
            transport,
            &paths,
            &|message| warning(py, message),
        )
    })
    .map_err(|error| subject_location_error(py, error.into_kerykeion_error()))?;
    let (data, selection) = arguments
        .with_civil(civil)
        .into_core_with_selection(&mut |message| warning(py, message))
        .map_err(|error| core_error(py, error))?;
    let result =
        calculate_result_with_selection(py, &captured, &data, &paths, Some(selection), false)?;
    subject_model(py, &result, data.calculate_nutation)
}

/// Mutable public fields to publish before returning the validation result.
#[pyclass(module = "kerykeion._native")]
struct SubjectFieldUpdate {
    #[pyo3(get)]
    fields: Py<PyDict>,
    error: Option<PyErr>,
}

#[pymethods]
impl SubjectFieldUpdate {
    fn check(&self, py: Python<'_>) -> PyResult<()> {
        self.error
            .as_ref()
            .map_or(Ok(()), |error| Err(error.clone_ref(py)))
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ConfigurationFields {
    zodiac_type: String,
    sidereal_mode: Option<String>,
    houses_system_identifier: String,
    perspective_type: String,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
    calculate_nakshatra: bool,
    nakshatra_ayanamsa: Option<String>,
}

/// Validate the declared fields and return normalized fields with any failure.
#[pyfunction]
#[pyo3(signature = (*, fields))]
fn subject_configuration_validate_typed(
    py: Python<'_>,
    fields: ConfigurationFields,
) -> PyResult<SubjectFieldUpdate> {
    let mut input = kerykeion_core::subjects::subject::ChartConfigurationInput {
        zodiac_type: &fields.zodiac_type,
        sidereal_mode: fields.sidereal_mode.as_deref(),
        houses_system_identifier: &fields.houses_system_identifier,
        perspective_type: &fields.perspective_type,
        custom_ayanamsa_t0: fields.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: fields.custom_ayanamsa_ayan_t0,
        calculate_nakshatra: fields.calculate_nakshatra,
        nakshatra_ayanamsa: fields.nakshatra_ayanamsa.as_deref(),
    };
    let result = input.validate_with_notice(&mut |message| {
        crate::diagnostics::python_logger(py, "kerykeion.astrological_subject.factory")
            .and_then(|logger| logger.call_method1("info", (message,)))
            .map(|_| ())
            .map_err(crate::convert::callback_error)
    });
    let updates = PyDict::new(py);
    updates.set_item("zodiac_type", input.zodiac_type)?;
    updates.set_item("sidereal_mode", input.sidereal_mode)?;
    Ok(SubjectFieldUpdate {
        fields: updates.unbind(),
        error: result.err().map(|error| core_error(py, error)),
    })
}

/// Prepare public decimal-degree coordinates through Core, retaining the real
/// latitude and existing normalization/error rules without a Python callback.
#[pyfunction]
#[pyo3(signature = (*, latitude, longitude))]
fn subject_location_prepare_typed(
    py: Python<'_>,
    latitude: f64,
    longitude: Option<f64>,
) -> PyResult<(f64, Option<f64>)> {
    kerykeion_core::subjects::location::prepare_coordinates(latitude, longitude)
        .map_err(|error| core_error(py, error))
}

/// Fetch public location data through the native client and shared admission.
/// Public cache configuration is converted once at entry. HTTP runs detached;
/// the raw payload and admitted partial updates are projected before any error.
#[pyfunction]
#[pyo3(signature = (*, city, nation, username, days, default_cache))]
fn subject_location_fetch_typed(
    py: Python<'_>,
    city: String,
    nation: String,
    username: String,
    days: i64,
    default_cache: &Bound<'_, PyAny>,
) -> PyResult<SubjectFieldUpdate> {
    use kerykeion_core::subjects::location::{FetchGeonames, LocationFetch};
    let cache = kerykeion_core::subjects::location::cache_names::choose_cache_name(
        None,
        || {
            Ok::<_, PyErr>(
                std::env::var_os(kerykeion_core::subjects::location::GEONAMES_CACHE_ENV_VAR)
                    .filter(|path| !path.is_empty())
                    .map(std::path::PathBuf::from),
            )
        },
        || default_cache.extract::<std::path::PathBuf>(),
    )?;
    let cache = match cache {
        kerykeion_core::subjects::location::cache_names::CacheName::Convert(path)
        | kerykeion_core::subjects::location::cache_names::CacheName::Default(path) => path,
    };
    let days = if days <= 0 {
        0
    } else {
        u32::try_from(days)
            .map_err(|_| pyo3::exceptions::PyValueError::new_err("cache expiration is too large"))?
    };
    let logger = crate::diagnostics::python_logger(py, "kerykeion.astrological_subject.factory")?;
    logger.call_method1(
        "info",
        (format!(
            "Fetching timezone/coordinates for {city}, {nation} from geonames"
        ),),
    )?;
    let (fields, update, network_errors) = py
        .detach(move || {
            let transport = HttpGeonamesTransport::new();
            let mut client =
                FetchGeonames::new(&city, &nation, &username, days, Some(&cache), &transport);
            let mut network_errors = Vec::new();
            let fields = client.get_serialized_fields_with_errors(&mut |family, message| {
                network_errors.push((family.to_owned(), message.to_owned()));
            })?;
            let update = LocationFetch::from_fields(&city, &fields);
            Ok::<_, kerykeion_core::KerykeionError>((fields, update, network_errors))
        })
        .map_err(|error| core_error(py, error))?;
    for (family, message) in network_errors {
        let endpoint = match family.as_str() {
            "timezone" => kerykeion_core::subjects::location::GEONAMES_TIMEZONE_URL,
            _ => kerykeion_core::subjects::location::GEONAMES_SEARCH_URL,
        };
        crate::diagnostics::python_logger(py, "kerykeion.geonames.fetcher")?.call_method1(
            "error",
            (
                format!("GeoNames {family} network error for %s: %s"),
                endpoint,
                message,
            ),
        )?;
    }
    let payload = PyDict::new(py);
    for (key, value) in &fields {
        payload.set_item(key, pythonize::pythonize(py, value)?)?;
    }
    let updates = PyDict::new(py);
    updates.set_item("city_data", payload)?;
    if let Some(nation) = update.nation {
        updates.set_item("nation", pythonize::pythonize(py, &nation)?)?;
    }
    if let Some(longitude) = update.longitude {
        updates.set_item("lng", longitude)?;
    }
    if let Some(latitude) = update.latitude {
        updates.set_item("lat", latitude)?;
    }
    if let Some(timezone) = update.timezone {
        updates.set_item("tz_str", pythonize::pythonize(py, &timezone)?)?;
    }
    Ok(SubjectFieldUpdate {
        fields: updates.unbind(),
        error: update
            .result
            .err()
            .map(|error| subject_location_error(py, error)),
    })
}

/// Project the factory's GeoNames failures through the public exception class.
fn subject_location_error(py: Python<'_>, error: kerykeion_core::KerykeionError) -> PyErr {
    match error {
        kerykeion_core::KerykeionError::NetworkError(message) => {
            crate::canonical::application_error(py, &message, None)
        }
        error => core_error(py, error),
    }
}

/// Register the subject factories, location helpers and configuration updates.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<SubjectFieldUpdate>()?;
    relocated::register(module)?;
    module.add_function(wrap_pyfunction!(
        subject_configuration_validate_typed,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(subject_location_prepare_typed, module)?)?;
    module.add_function(wrap_pyfunction!(subject_location_fetch_typed, module)?)?;
    module.add_function(wrap_pyfunction!(subject_from_iso_typed, module)?)?;
    module.add_function(wrap_pyfunction!(subject_from_current_typed, module)?)?;
    module.add_function(wrap_pyfunction!(subject_from_birth_data, module)?)
}
