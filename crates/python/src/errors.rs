//! Typed Core error, diagnostic and explicit exception-chain projection.

use kerykeion_core::foundation::error::{
    ErrorKind, KerykeionError, ModelErrorLocation, ModelFieldError,
};
use kerykeion_core::subjects::subject::CalculationEffect;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFloat, PyInt, PyList, PyModule, PyString, PyTuple};

pyo3::create_exception!(_native, NativeCalculationError, PyException);
pyo3::create_exception!(_native, NativeStarQueryError, PyException);
pyo3::create_exception!(_native, NativeOccultationSearchError, PyException);
pyo3::create_exception!(_native, NativeOccultationBodyError, PyException);
pyo3::create_exception!(_native, NativeEclipseSearchError, PyException);
pyo3::create_exception!(_native, NativePositionQueryError, PyException);
pyo3::create_exception!(_native, NativeNodesQueryError, PyException);
pyo3::create_exception!(_native, NativeRiseQueryError, PyException);
pyo3::create_exception!(_native, NativeCrossingSearchError, PyException);
pyo3::create_exception!(_native, NativeUtcConversionError, PyException);

/// Transport native calendar categories and leap verdicts without parsing text.
///
/// Public Session failures keep their native Display message. Argument-only
/// leap verdicts retain their separate civil-label carrier; existing Core
/// configuration failures retain their generic native protocol.
pub(super) fn native_utc_leb_error(
    cause: kerykeion_core::backend::libephemeris::RawUtcError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawUtcError;
    match cause {
        RawUtcError::Public(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "Error", message))
        }
        RawUtcError::Value(message) => pyo3::exceptions::PyValueError::new_err(message),
        RawUtcError::InputValidation(message) => Python::attach(|py| {
            crate::convert::ephe::public_error(py, "InputValidationError", message)
        }),
        RawUtcError::DataNotFound(message) => Python::attach(|py| {
            crate::convert::ephe::public_error(py, "DataNotFoundError", message)
        }),
        RawUtcError::NativeCalculation(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "CalculationError", message))
        }
        RawUtcError::Configuration(message) => Python::attach(|py| {
            crate::convert::ephe::public_error(py, "ConfigurationError", message)
        }),
        RawUtcError::InvalidTime => NativeUtcConversionError::new_err(("invalid_time", "")),
        RawUtcError::NoLeapSecond => NativeUtcConversionError::new_err(("no_leap_second", "")),
        RawUtcError::Calculation(error) => native_error(error, &[]),
    }
}

/// Preserve an actual native solar divergence separately from calculation errors.
///
/// The typed divergence maps to the source search message, without parsing
/// error text or creating a candidate day. Configuration/data/frame failures
/// keep their native structured transport; public error chains are facade-owned.
pub(super) fn native_solar_crossing_error(
    cause: kerykeion_core::backend::libephemeris::RawSolarCrossingError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawSolarCrossingError;
    match cause {
        RawSolarCrossingError::Diverged => {
            NativeCrossingSearchError::new_err("Solar crossing search diverged")
        }
        RawSolarCrossingError::Public(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "Error", message))
        }
        RawSolarCrossingError::MissingObserver {
            message,
            suggestion,
        } => Python::attach(|py| leb_missing_observer(py, message, suggestion)),
        RawSolarCrossingError::Calculation(error) => native_error(error, &[]),
    }
}

/// Preserve an actual native lunar divergence separately from calculation errors.
///
/// The typed divergence maps to the source search message, without parsing
/// error text or creating a candidate day. Configuration/data/frame failures
/// keep their native structured transport; public error chains are facade-owned.
pub(super) fn native_lunar_crossing_error(
    cause: kerykeion_core::backend::libephemeris::RawLunarCrossingError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawLunarCrossingError;
    match cause {
        RawLunarCrossingError::Diverged => {
            NativeCrossingSearchError::new_err("Moon crossing search diverged")
        }
        RawLunarCrossingError::Public(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "Error", message))
        }
        RawLunarCrossingError::MissingObserver {
            message,
            suggestion,
        } => Python::attach(|py| leb_missing_observer(py, message, suggestion)),
        RawLunarCrossingError::Calculation(error) => native_error(error, &[]),
    }
}

/// Preserve an actual native lunar-node divergence separately from calculation errors.
///
/// The typed divergence maps to the source search message, without parsing
/// error text or creating a candidate day. Configuration/data/frame failures
/// keep their native structured transport; public error chains are facade-owned.
pub(super) fn native_node_crossing_error(
    cause: kerykeion_core::backend::libephemeris::RawNodeCrossingError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawNodeCrossingError;
    match cause {
        RawNodeCrossingError::Diverged => {
            NativeCrossingSearchError::new_err("Moon node crossing search diverged")
        }
        RawNodeCrossingError::Public(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "Error", message))
        }
        RawNodeCrossingError::MissingObserver {
            message,
            suggestion,
        } => Python::attach(|py| leb_missing_observer(py, message, suggestion)),
        RawNodeCrossingError::Calculation(error) => native_error(error, &[]),
    }
}

/// Keep an actual native heliocentric divergence distinct from calculation errors.
///
/// Typed divergence maps to its source message; other failures retain the
/// structured native transport. No error text, candidate day or chain is guessed.
pub(super) fn native_helio_crossing_error(
    cause: kerykeion_core::backend::libephemeris::RawHelioCrossingError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawHelioCrossingError;
    match cause {
        RawHelioCrossingError::Diverged => {
            NativeCrossingSearchError::new_err("Heliocentric crossing search diverged")
        }
        RawHelioCrossingError::Public(message) => {
            Python::attach(|py| crate::convert::ephe::public_error(py, "Error", message))
        }
        RawHelioCrossingError::MissingObserver {
            message,
            suggestion,
        } => Python::attach(|py| leb_missing_observer(py, message, suggestion)),
        RawHelioCrossingError::Calculation(error) => native_error(error, &[]),
    }
}

/// Preserve typed native position admission verdicts without parsing error text.
///
/// Observer absence and uncurated numbered-body identity enter the facade's
/// public error protocol. Clock/data/frame failures retain native structured
/// calculation errors; this does not synthesize a place or data verdict.
pub(super) fn native_position_error(
    cause: kerykeion_core::backend::libephemeris::RawPositionError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawPositionError;
    match cause {
        RawPositionError::Range(range) => native_error(range.into_domain(), &[]),
        RawPositionError::Body(body) => native_error(body.into_domain(), &[]),
        RawPositionError::MissingObserver => {
            NativePositionQueryError::new_err(("observer", None::<i32>))
        }
        RawPositionError::UncuratedAsteroid(body) => {
            NativePositionQueryError::new_err(("uncurated_asteroid", body))
        }
        RawPositionError::LebDataUnavailable(message) => leb_data_unavailable(message),
        RawPositionError::Calculation(error) | RawPositionError::Public { cause: error, .. } => {
            native_error(error, &[])
        }
    }
}

/// Expose the exact failed sample and producer window on the public handle.
///
/// The SDK does not attach a civil date, body name or file to this verdict.
/// Deriving those here would require unrelated calendar or catalog reads.
pub(crate) fn ephemeris_range(
    py: Python<'_>,
    range: &kerykeion_core::backend::libephemeris::EphemerisRange,
) -> PyErr {
    let make_error = || {
        let class = py
            .import("kerykeion.ephemeris_backend.backend")?
            .getattr("EphemerisRangeError")?;
        let message = PyString::new(py, &range.to_string());
        let error = class.call1((&message,))?;
        error.setattr("message", message)?;
        error.setattr("requested_jd", range.requested_jd)?;
        error.setattr("start_jd", range.start_jd)?;
        error.setattr("end_jd", range.end_jd)?;
        error.setattr("start_date", py.None())?;
        error.setattr("end_date", py.None())?;
        error.setattr("body_id", range.body_id)?;
        error.setattr("body_name", py.None())?;
        error.setattr("ephemeris_file", py.None())?;
        Ok(error)
    };
    match make_error() {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

/// Construct the public observer configuration exception with its SDK fields.
pub(crate) fn leb_missing_observer(
    py: Python<'_>,
    message: String,
    suggestion: &'static str,
) -> PyErr {
    match py
        .import("kerykeion.ephemeris_backend.backend")
        .and_then(|module| module.getattr("ConfigurationError"))
        .and_then(|class| class.call1((message, "observer_location", suggestion)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

pub(crate) fn leb_data_unavailable(message: String) -> PyErr {
    Python::attach(|py| crate::convert::ephe::public_error(py, "DataNotFoundError", message))
}

/// Preserve typed native search detail separately from calculation failures.
///
/// Impossible/exhausted eclipse searches carry their actual message for the
/// facade's public Error. Clock/provider/configuration errors retain native
/// structured fields. No error text is parsed and no event is synthesized.
pub(super) fn native_eclipse_error(
    cause: kerykeion_core::backend::libephemeris::RawEclipseError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawEclipseError;
    match cause {
        RawEclipseError::Search(detail) => NativeEclipseSearchError::new_err(detail),
        RawEclipseError::Calculation(error) => native_error(error, &[]),
    }
}

/// Preserve native occultation search details and v1 query metadata.
///
/// Validation/exhaustion use the source public Error category; catalogue errors
/// keep their existing typed protocol; an uncurated asteroid retains its id
/// for the public illegal-body record; a missing original stored channel carries
/// a distinct tag/id without parsing text. Missing observers keep the SDK's
/// configuration advice. Other calculation failures stay native.
/// This transport neither classifies text nor creates event/contact values.
pub(super) fn native_occultation_error(
    cause: kerykeion_core::backend::libephemeris::RawOccultationError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawOccultationError;
    match cause {
        RawOccultationError::Value(message) => pyo3::exceptions::PyValueError::new_err(message),
        RawOccultationError::Search(detail) => NativeOccultationSearchError::new_err(detail),
        RawOccultationError::MissingObserver {
            message,
            suggestion,
        } => Python::attach(|py| leb_missing_observer(py, message, suggestion)),
        RawOccultationError::Star(error) => native_star_error(error),
        RawOccultationError::UncuratedAsteroid(body) => NativeOccultationBodyError::new_err(body),
        RawOccultationError::MissingStoredBody(body) => {
            NativeOccultationBodyError::new_err(("missing_stored", body))
        }
        RawOccultationError::Calculation(error) => native_error(error, &[]),
    }
}

/// Project the actual rejected sample after releasing the stellar session.
pub(crate) fn facade_star_error(
    py: Python<'_>,
    cause: kerykeion_core::backend::libephemeris::RawStarError,
) -> PyErr {
    match cause {
        kerykeion_core::backend::libephemeris::RawStarError::Range(range) => {
            ephemeris_range(py, &range)
        }
        other => native_star_error(other),
    }
}

/// Preserve native lookup metadata without classifying human-readable text.
///
/// Args are message and native search form; the public facade attaches the
/// original Python query to its source exception. Invalid numeric grammar is
/// ValueError, missing observer uses a separate configuration marker, and all
/// calculation errors retain the existing typed transport. No astronomy runs.
pub(super) fn native_star_error(
    cause: kerykeion_core::backend::libephemeris::RawStarError,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::RawStarError;
    match cause {
        RawStarError::NotFound {
            message,
            search_type,
        } => NativeStarQueryError::new_err((message, search_type)),
        RawStarError::InvalidQuery(input) => {
            pyo3::exceptions::PyValueError::new_err(format!("invalid fixed-star query: {input}"))
        }
        RawStarError::MissingObserver => NativeStarQueryError::new_err((
            "topocentric position requested (FLG_TOPOCTR) but no geographic position set; call set_topo() first",
            "observer_location",
        )),
        RawStarError::Range(range) => native_error(range.into_domain(), &[]),
        RawStarError::Calculation(error) => native_error(error, &[]),
    }
}

/// Exact variant identity; callers must not classify human-readable text.
fn kind(cause: &KerykeionError) -> &'static str {
    use KerykeionError::*;
    match cause {
        InvalidDateTime(_) => "invalid_datetime",
        UnknownTimezone(_) => "unknown_timezone",
        AmbiguousWallTime(_) => "ambiguous_wall_time",
        NonexistentWallTime(_) => "nonexistent_wall_time",
        UnrepresentableInstant(_) => "unrepresentable_instant",
        UnknownValue { .. } => "unknown_value",
        InvalidConfiguration(_)
        | InvalidConfigurationWithCause { .. }
        | ModelValidation { .. }
        | ModelValidationErrors { .. }
        | ModelValidationRawErrors { .. } => "invalid_configuration",
        ApplicationError(_) | ApplicationWithCause { .. } => "application_error",
        Callback(_) => "callback",
        InvalidValue(_) => "invalid_value",
        MissingIndex(_) => "missing_index",
        InvalidType(_) => "type_error",
        OperationFailed(_) => "runtime_error",
        NumericalOverflow(_) => "overflow_error",
        MissingField { .. } => "attribute_error",
        EmptyActivePoints(_) => "empty_active_points",
        InvalidCoordinates(_) => "invalid_coordinates",
        RequiredCalculationFailed { .. } => "required_calculation_failed",
        OptionalPointOmitted { .. } => "optional_point_omitted",
        UnsupportedCapability { .. } => "unsupported_capability",
        SamplingLimit(_) => "sampling_limit",
        InternalError(_) => "internal_error",
        BackendFailure(_) => "backend_failure",
        NetworkError(_) => "network_error",
        IoError { .. } => "io_error",
    }
}

/// Private effect protocol: decision, category and detail. Star-count details
/// are `calculated,attempted` decimal counts; other details retain error text.
pub(super) type EffectRecord = (&'static str, &'static str, String);

/// Preserve one decision and its underlying error category/text for live delivery.
pub(super) fn effect_record(effect: &CalculationEffect) -> EffectRecord {
    let (decision, cause) = match effect {
        CalculationEffect::AssumedDiurnal(cause)
        | CalculationEffect::AyanamsaUnavailable(cause) => (effect.decision().name(), cause),
        CalculationEffect::FixedStarsIncomplete {
            attempted,
            calculated,
        } => {
            return (
                effect.decision().name(),
                "catalog_counts",
                format!("{calculated},{attempted}"),
            );
        }
    };
    (decision, kind(cause), cause.to_string())
}

/// Preserve effect order, decision identity and underlying error category/text.
pub(super) fn effect_records(effects: &[CalculationEffect]) -> Vec<EffectRecord> {
    effects.iter().map(effect_record).collect()
}

/// Native calculation errors carry effect records until the caller selects a public exception.
#[derive(Clone, Copy)]
enum ErrorBoundary {
    Application,
    Calculation,
}

/// Convert Core failures from a Python application entry point.
pub(crate) fn application_boundary_error(py: Python<'_>, cause: KerykeionError) -> PyErr {
    project_error(py, &cause, &[], ErrorBoundary::Application)
}

/// Convert a calculation failure and its ordered effect records into Python.
pub(super) fn native_error(cause: KerykeionError, effects: &[CalculationEffect]) -> PyErr {
    Python::attach(|py| project_error(py, &cause, effects, ErrorBoundary::Calculation))
}

fn project_error(
    py: Python<'_>,
    error: &KerykeionError,
    effects: &[CalculationEffect],
    boundary: ErrorBoundary,
) -> PyErr {
    use KerykeionError::*;
    use pyo3::exceptions::{
        PyAttributeError, PyIndexError, PyOverflowError, PyRuntimeError, PyTypeError, PyValueError,
    };
    use std::error::Error as _;

    let message = || error.to_string();
    let calculation =
        || NativeCalculationError::new_err((kind(error), message(), effect_records(effects)));
    let application = matches!(boundary, ErrorBoundary::Application);
    let source = || {
        error
            .source()
            .map(|cause| project_source(py, cause, boundary))
    };
    let projected = match error.kind() {
        ErrorKind::ModelValidation => match error {
            ModelValidationErrors { model, errors } => {
                match model_validation_exception(py, model, errors, |py, input| {
                    Ok(pythonize::pythonize(py, input)?)
                }) {
                    Ok(error) | Err(error) => error,
                }
            }
            ModelValidationRawErrors { model, errors } => {
                match model_validation_exception(py, model, errors, model_input_to_python) {
                    Ok(error) | Err(error) => error,
                }
            }
            _ => calculation(),
        },
        ErrorKind::InvalidConfiguration if application || error.source().is_some() => {
            return crate::canonical::application_error(py, &message(), source());
        }
        ErrorKind::Application => {
            return application_exception(py, boundary, &message(), source());
        }
        ErrorKind::InvalidValue => PyValueError::new_err(message()),
        ErrorKind::MissingIndex => PyIndexError::new_err(message()),
        ErrorKind::Callback => {
            return source().unwrap_or_else(|| PyRuntimeError::new_err(message()));
        }
        ErrorKind::InvalidType => PyTypeError::new_err(message()),
        ErrorKind::OperationFailed => PyRuntimeError::new_err(message()),
        ErrorKind::OutOfRange => PyOverflowError::new_err(message()),
        ErrorKind::MissingField => {
            let message = message();
            if !application && let MissingField { name, .. } = error {
                let attributes = PyDict::new(py);
                let constructed = attributes
                    .set_item("name", *name)
                    .and_then(|()| attributes.set_item("obj", py.None()))
                    .and_then(|()| {
                        py.get_type::<PyAttributeError>()
                            .call((message,), Some(&attributes))
                    });
                match constructed {
                    Ok(value) => PyErr::from_value(value),
                    Err(failure) => return failure,
                }
            } else {
                PyAttributeError::new_err(message)
            }
        }
        ErrorKind::CivilRange if application => {
            // Application methods expose the failed civil component directly.
            let message = match error {
                InvalidDateTime(detail) => detail.clone(),
                _ => message(),
            };
            crate::canonical::application_error(py, &message, None)
        }
        ErrorKind::InvalidCoordinates
        | ErrorKind::EmptySelection
        | ErrorKind::Timezone(_)
        | ErrorKind::UnknownKey
        | ErrorKind::RequiredCalculation
            if application =>
        {
            crate::canonical::application_error(py, &message(), None)
        }
        ErrorKind::CivilRange
        | ErrorKind::InvalidConfiguration
        | ErrorKind::InvalidCoordinates
        | ErrorKind::EmptySelection
        | ErrorKind::Timezone(_)
        | ErrorKind::UnknownKey
        | ErrorKind::RequiredCalculation
        | ErrorKind::OptionalCalculation
        | ErrorKind::Unsupported
        | ErrorKind::SamplingLimit
        | ErrorKind::Internal
        | ErrorKind::Backend
        | ErrorKind::Network
        | ErrorKind::Io(_) => calculation(),
    };
    if let Some(cause) = source() {
        projected.set_cause(py, Some(cause));
    }
    projected
}

fn project_source(
    py: Python<'_>,
    source: &(dyn std::error::Error + 'static),
    boundary: ErrorBoundary,
) -> PyErr {
    if let Some(error) = source.downcast_ref::<PyErr>() {
        return error.clone_ref(py);
    }
    if let Some(error) = source.downcast_ref::<KerykeionError>() {
        return project_error(py, error, &[], boundary);
    }
    if let Some(error) = source.downcast_ref::<std::io::Error>() {
        let error = error.raw_os_error().map_or_else(
            || std::io::Error::new(error.kind(), error.to_string()),
            std::io::Error::from_raw_os_error,
        );
        return error.into();
    }
    let error = pyo3::exceptions::PyRuntimeError::new_err(source.to_string());
    if let Some(cause) = source.source() {
        error.set_cause(py, Some(project_source(py, cause, boundary)));
    }
    error
}

fn application_exception(
    py: Python<'_>,
    boundary: ErrorBoundary,
    message: &str,
    cause: Option<PyErr>,
) -> PyErr {
    match boundary {
        ErrorBoundary::Application => crate::canonical::application_error(py, message, cause),
        ErrorBoundary::Calculation => {
            // Low-level calculation calls use the exported schema declaration.
            let projected = PyModule::import(py, "kerykeion.schemas")
                .and_then(|module| module.getattr("KerykeionException"))
                .and_then(|class| class.call1((message,)))
                .map(PyErr::from_value);
            match (projected, cause) {
                (Ok(error), Some(cause)) => {
                    error.set_context(py, Some(cause.clone_ref(py)));
                    error.set_cause(py, Some(cause));
                    error
                }
                (Err(error), Some(cause)) => crate::canonical::caught_error(py, error, cause),
                (Ok(error) | Err(error), None) => error,
            }
        }
    }
}

/// Project a checked detail only inside a Kerykeion-owned application error.
/// The runtime version is native ABI metadata; no datetime constructor, parser,
/// arithmetic callback or Python diagnostic is executed to format the message.
fn model_validation_exception<'py, I>(
    py: Python<'py>,
    model: &str,
    errors: &[ModelFieldError<I>],
    project_input: impl Fn(Python<'py>, &I) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<PyErr> {
    let class = PyModule::import(py, "pydantic")?.getattr("ValidationError")?;
    let constructor = class.getattr("from_exception_data")?;
    let records = PyList::empty(py);
    for error in errors {
        let record = PyDict::new(py);
        record.set_item("type", error.code)?;
        let location = error.location.iter().map(|component| match component {
            ModelErrorLocation::Field(field) => PyString::new(py, field).into_any(),
            ModelErrorLocation::Index(index) => PyInt::new(py, *index).into_any(),
        });
        record.set_item("loc", PyTuple::new(py, location)?)?;
        if let Some(ordered) = &error.ordered_input {
            record.set_item("input", model_input_to_python(py, ordered.as_ref())?)?;
        } else {
            record.set_item("input", project_input(py, &error.input)?)?;
        }
        if let Some(context) = &error.context {
            let converted = pythonize::pythonize(py, context)?.cast_into::<PyDict>()?;
            if error.code == "value_error"
                && let Some(serde_json::Value::String(message)) = context.get("error")
            {
                let original = pyo3::exceptions::PyValueError::new_err(message.clone());
                converted.set_item("error", original.value(py))?;
            }
            record.set_item("ctx", converted)?;
        }
        records.append(record)?;
    }
    Ok(PyErr::from_value(constructor.call1((model, records))?))
}

/// Construct boundary containers/scalars without changing native decode policy.
/// Typed and raw diagnostic inputs and chart settings reuse these same intrinsic
/// constructors. Big integers and ordered containers retain their contents;
/// conversion failures propagate unchanged.
pub(super) fn model_input_to_python<'py>(
    py: Python<'py>,
    value: &kerykeion_core::foundation::json::Value,
) -> PyResult<Bound<'py, PyAny>> {
    use kerykeion_core::foundation::json::Value as RawJson;
    match value {
        RawJson::Null => Ok(py.None().into_bound(py)),
        RawJson::Bool(value) => Ok(value.into_pyobject(py)?.to_owned().into_any()),
        RawJson::Number(value) => {
            if value.is_f64() {
                Ok(PyFloat::new(py, value.as_f64().expect("admitted native float")).into_any())
            } else {
                py.get_type::<PyInt>().call1((value.to_string(),))
            }
        }
        RawJson::Integer(value) => py.get_type::<PyInt>().call1((value.to_string(),)),
        RawJson::String(value) => Ok(PyString::new(py, value).into_any()),
        RawJson::Array(values) => {
            let values = values
                .iter()
                .map(|value| model_input_to_python(py, value))
                .collect::<PyResult<Vec<_>>>()?;
            Ok(PyList::new(py, values)?.into_any())
        }
        RawJson::Object(values) => {
            let result = PyDict::new(py);
            for (key, value) in values {
                result.set_item(key, model_input_to_python(py, value)?)?;
            }
            Ok(result.into_any())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn missing_field_projects_python_attribute_error_metadata() {
        Python::initialize();
        Python::attach(|py| {
            let message = "required field is missing";
            let missing = KerykeionError::MissingField {
                name: "required_field",
                message: message.into(),
            };
            for (error, name) in [
                (native_error(missing.clone(), &[]), Some("required_field")),
                (application_boundary_error(py, missing), None),
            ] {
                assert!(error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py));
                let value = error.value(py);
                assert_eq!(value.str().unwrap(), message);
                assert_eq!(
                    value
                        .getattr("args")
                        .unwrap()
                        .extract::<(String,)>()
                        .unwrap(),
                    (message.into(),)
                );
                assert_eq!(
                    value
                        .getattr("name")
                        .unwrap()
                        .extract::<Option<String>>()
                        .unwrap(),
                    name.map(String::from)
                );
                assert!(value.getattr("obj").unwrap().is_none());
            }
        });
    }

    #[test]
    fn native_calendar_calculation_failure_uses_the_public_error_family() {
        let _python_test = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let error = native_utc_leb_error(
                kerykeion_core::backend::libephemeris::RawUtcError::NativeCalculation(
                    "native calendar failure".into(),
                ),
            );
            let backend = py.import("kerykeion.ephemeris_backend.backend").unwrap();
            let expected = backend.getattr("CalculationError").unwrap();
            assert!(error.value(py).is_instance(&expected).unwrap());
            assert_eq!(error.get_type(py).name().unwrap(), "CalculationError");
            assert_eq!(error.value(py).str().unwrap(), "native calendar failure");
        });
    }

    /// The actual parser error reaches the public exception projection without
    /// importing application code. Owned declarations are restored even if
    /// setup or observation fails; assertions run after the test lock is released.
    #[test]
    fn native_iso_parser_error_keeps_explicit_cause_and_current_declaration() {
        use pyo3::types::{PyCFunction, PyDict, PyList, PyTuple, PyType};
        use std::error::Error as _;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct RestoreModules<'py> {
            modules: Bound<'py, PyDict>,
            saved: Vec<(&'static str, Option<Bound<'py, PyAny>>)>,
        }
        impl Drop for RestoreModules<'_> {
            fn drop(&mut self) {
                for (name, value) in &self.saved {
                    if let Some(value) = value {
                        let _ = self.modules.set_item(*name, value);
                    } else {
                        let _ = self.modules.del_item(*name);
                    }
                }
            }
        }
        let observed = {
            let _python_test = crate::PYTHON_TEST_LOCK.lock().unwrap();
            Python::initialize();
            Python::attach(|py| -> PyResult<Vec<(String, bool, String)>> {
                let modules_value = py.import("sys")?.getattr("modules")?;
                let modules = modules_value.cast::<PyDict>()?;
                let _restore = RestoreModules {
                    modules: modules.clone(),
                    saved: vec![
                        ("kerykeion", modules.get_item("kerykeion")?),
                        ("kerykeion.schemas", modules.get_item("kerykeion.schemas")?),
                    ],
                };
                let package = PyModule::new(py, "kerykeion")?;
                package.setattr("__path__", PyList::empty(py))?;
                let schemas = PyModule::new(py, "kerykeion.schemas")?;
                let namespace = PyDict::new(py);
                namespace.set_item("__module__", "owned.schemas")?;
                let nominal = py.get_type::<PyType>().call1((
                    "KerykeionException",
                    PyTuple::new(py, [py.get_type::<PyException>()])?,
                    namespace,
                ))?;
                schemas.setattr("KerykeionException", &nominal)?;
                package.setattr("schemas", &schemas)?;
                modules.set_item("kerykeion", &package)?;
                modules.set_item("kerykeion.schemas", &schemas)?;
                let mut observed = Vec::new();
                for (raw, detail) in [
                    ("bad", "Invalid isoformat string: 'bad'"),
                    ("2023-13-01", "month must be in 1..12"),
                ] {
                    let native =
                        kerykeion_core::foundation::time::parse_iso_utc_fields(raw).unwrap_err();
                    let native_source = native
                        .source()
                        .and_then(std::error::Error::source)
                        .expect("the argument error retains the parser failure")
                        .to_string();
                    let projected = native_error(native, &[]);
                    let value = projected.value(py);
                    let cause = value.getattr("__cause__")?;
                    let context = value.getattr("__context__")?;
                    let parser_failure = cause.getattr("__cause__")?;
                    let message = format!(
                        "Invalid ISO UTC timestamp '{raw}': {detail}. Expected an ISO 8601 \
                         datetime such as '2023-06-15T14:30:00Z'."
                    );
                    let correct = value.get_type().is(&nominal)
                        && value.getattr("args")?.extract::<(String,)>()? == (message.clone(),)
                        && value.str()?.to_str()? == message
                        && cause.is_instance_of::<pyo3::exceptions::PyValueError>()
                        && cause.is(&context)
                        && cause.getattr("args")?.extract::<(String,)>()? == (detail.into(),)
                        && parser_failure.is_instance_of::<NativeCalculationError>()
                        && parser_failure
                            .getattr("args")?
                            .get_item(1)?
                            .extract::<String>()?
                            == native_source
                        && cause.getattr("__context__")?.is_none()
                        && value.getattr("__suppress_context__")?.is_truthy()?;
                    observed.push((raw.into(), correct, value.str()?.to_str()?.into()));
                }
                let marker = pyo3::exceptions::PyRuntimeError::new_err("owned constructor failure");
                let raised = marker.clone_ref(py);
                let calls = Arc::new(AtomicUsize::new(0));
                let counted = calls.clone();
                let constructor = PyCFunction::new_closure(
                    py,
                    None,
                    None,
                    move |args: &Bound<'_, PyTuple>,
                          _kwargs: Option<&Bound<'_, PyDict>>|
                          -> PyResult<()> {
                        counted.fetch_add(1, Ordering::SeqCst);
                        Err(raised.clone_ref(args.py()))
                    },
                )?;
                schemas.setattr("KerykeionException", constructor)?;
                let native =
                    kerykeion_core::foundation::time::parse_iso_utc_fields("bad").unwrap_err();
                let projected = native_error(native, &[]);
                let value = projected.value(py);
                let context = value.getattr("__context__")?;
                let correct = value.is(marker.value(py))
                    && calls.load(Ordering::SeqCst) == 1
                    && value.getattr("__cause__")?.is_none()
                    && !value.getattr("__suppress_context__")?.is_truthy()?
                    && context.is_instance_of::<pyo3::exceptions::PyValueError>()
                    && context.getattr("args")?.extract::<(String,)>()?
                        == ("Invalid isoformat string: 'bad'".into(),);
                observed.push(("constructor".into(), correct, value.str()?.to_str()?.into()));
                Ok(observed)
            })
        };
        let observed = observed.expect("owned nominal exception fixture");
        assert!(
            observed.iter().all(|(_, correct, _)| *correct),
            "{observed:?}"
        );
    }

    /// Raw field records reconstruct Python integers and ordered containers
    /// without adding an explicit cause or an unrelated context.
    #[test]
    fn native_raw_model_validation_keeps_bigint_inputs_and_ordered_containers() {
        use kerykeion_core::foundation::json::Value as Raw;
        let _python_test = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let digits = "1234567890123456789012345678901234567890";
            let input = Raw::Integer(digits.parse().unwrap());
            let make_error = || KerykeionError::ModelValidationRawErrors {
                model: "Owned".into(),
                errors: vec![
                    ModelFieldError {
                        location: vec![ModelErrorLocation::Field("first".into())],
                        code: "string_type",
                        message: "Input should be a valid string".into(),
                        input: input.clone(),
                        ordered_input: None,
                        context: None,
                    },
                    ModelFieldError {
                        location: vec![ModelErrorLocation::Index(1)],
                        code: "string_type",
                        message: "Input should be a valid string".into(),
                        input: Raw::Object(vec![
                            ("z".into(), input.clone()),
                            ("a".into(), Raw::Bool(false)),
                        ]),
                        ordered_input: None,
                        context: None,
                    },
                ],
            };
            let projected = native_error(make_error(), &[]);
            let value = projected.value(py);
            let class = PyModule::import(py, "pydantic")
                .unwrap()
                .getattr("ValidationError")
                .unwrap();
            assert!(value.get_type().is(&class));
            assert_eq!(
                value.getattr("title").unwrap().extract::<String>().unwrap(),
                "Owned"
            );
            let records = value
                .call_method0("errors")
                .unwrap()
                .cast_into::<PyList>()
                .unwrap();
            assert_eq!(records.len(), 2);
            let first = records.get_item(0).unwrap().cast_into::<PyDict>().unwrap();
            let first_input = first.get_item("input").unwrap().unwrap();
            assert!(first_input.get_type().is(py.get_type::<PyInt>()));
            assert_eq!(first_input.str().unwrap().to_str().unwrap(), digits);
            assert_eq!(
                first
                    .get_item("loc")
                    .unwrap()
                    .unwrap()
                    .extract::<(String,)>()
                    .unwrap(),
                ("first".into(),)
            );
            let second = records.get_item(1).unwrap().cast_into::<PyDict>().unwrap();
            let map = second
                .get_item("input")
                .unwrap()
                .unwrap()
                .cast_into::<PyDict>()
                .unwrap();
            assert_eq!(map.keys().extract::<Vec<String>>().unwrap(), ["z", "a"]);
            assert!(
                map.get_item("z")
                    .unwrap()
                    .unwrap()
                    .get_type()
                    .is(py.get_type::<PyInt>())
            );
            assert_eq!(
                map.get_item("z")
                    .unwrap()
                    .unwrap()
                    .str()
                    .unwrap()
                    .to_str()
                    .unwrap(),
                digits
            );
            assert!(value.getattr("__cause__").unwrap().is_none());
            assert!(value.getattr("__context__").unwrap().is_none());
        });
    }
}
