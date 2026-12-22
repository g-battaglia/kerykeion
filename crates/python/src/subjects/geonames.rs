//! Thin public GeoNames bindings over Core's native client and TTL cache.

use std::path::PathBuf;
use std::sync::Mutex;

use kerykeion_core::subjects::location::client::LocationFields;
use kerykeion_core::subjects::location::{self, FetchGeonames, HttpGeonamesTransport};
use pyo3::exceptions::{PyOSError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyModule, PyString};
use serde_json::Value;

/// A native HTTP owner, with no Python session or third-party cache objects.
#[pyclass]
struct GeonamesSession {
    transport: Mutex<Option<HttpGeonamesTransport>>,
    cache_name: PathBuf,
    days: u32,
}

#[pymethods]
impl GeonamesSession {
    fn close(&self) -> PyResult<()> {
        *self
            .transport
            .lock()
            .map_err(|_| PyRuntimeError::new_err("GeoNames client lock is poisoned"))? = None;
        Ok(())
    }
}

fn path_object<'py>(py: Python<'py>, path: &PathBuf) -> PyResult<Bound<'py, PyAny>> {
    PyModule::import(py, "pathlib")?
        .getattr("Path")?
        .call1((path,))
}

fn cache_name(default: &Bound<'_, PyAny>, explicit: Option<PathBuf>) -> PyResult<PathBuf> {
    use location::cache_names::{CacheName, choose_cache_name};
    let selected = choose_cache_name(
        explicit,
        || {
            Ok::<_, PyErr>(
                std::env::var_os(location::GEONAMES_CACHE_ENV_VAR)
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from),
            )
        },
        || default.call0()?.extract::<PathBuf>(),
    )?;
    Ok(match selected {
        CacheName::Convert(path) | CacheName::Default(path) => path,
    })
}

#[pyfunction]
fn geonames_default_cache_name(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    path_object(py, &location::default_cache_name())
}

#[pyfunction]
#[pyo3(signature = (*, city, country, username, days, cache, default))]
fn geonames_initialize<'py>(
    py: Python<'py>,
    city: String,
    country: String,
    username: String,
    days: i64,
    cache: Option<PathBuf>,
    default: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let path = cache_name(default, cache)?;
    let days = location::client::prepare_cache(&path, days).map_err(|error| match error {
        kerykeion_core::KerykeionError::InvalidConfiguration(message) => {
            PyValueError::new_err(message)
        }
        kerykeion_core::KerykeionError::IoError { message, .. } => PyOSError::new_err(message),
        error => crate::convert::core_error(py, error),
    })?;
    let fields = PyDict::new(py);
    fields.set_item(
        "session",
        Py::new(
            py,
            GeonamesSession {
                transport: Mutex::new(Some(HttpGeonamesTransport::new())),
                cache_name: path,
                days,
            },
        )?,
    )?;
    fields.set_item("city_name", city)?;
    fields.set_item("country_code", country)?;
    fields.set_item("username", username)?;
    fields.set_item("base_url", location::GEONAMES_SEARCH_URL)?;
    fields.set_item("timezone_url", location::GEONAMES_TIMEZONE_URL)?;
    Ok(fields)
}

#[pyfunction]
#[pyo3(signature = (*, session))]
fn geonames_close(session: Option<PyRef<'_, GeonamesSession>>) -> PyResult<()> {
    if let Some(session) = session {
        session.close()?;
    }
    Ok(())
}

#[pyfunction]
#[pyo3(signature = (*, path))]
fn geonames_cache_path(py: Python<'_>, path: PathBuf) -> PyResult<Bound<'_, PyAny>> {
    path_object(py, &path)
}

fn log(py: Python<'_>, level: &str, message: &str, args: &[Value]) -> PyResult<()> {
    let logger = crate::diagnostics::python_logger(py, "kerykeion.geonames.fetcher")?;
    let arguments = std::iter::once(Ok(message.into_pyobject(py)?.into_any()))
        .chain(
            args.iter()
                .map(|value| pythonize::pythonize(py, value).map_err(PyErr::from)),
        )
        .collect::<PyResult<Vec<_>>>()?;
    logger
        .getattr(level)?
        .call1(pyo3::types::PyTuple::new(py, arguments)?)?;
    Ok(())
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct LookupRequest<'py> {
    session: Bound<'py, GeonamesSession>,
    city: String,
    country: String,
    username: String,
    search: String,
    timezone: String,
    #[pyo3(default)]
    coordinates: Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
}

fn request(py: Python<'_>, request: LookupRequest<'_>) -> PyResult<LocationFields> {
    let LookupRequest {
        session,
        city,
        country,
        username,
        search,
        timezone,
        coordinates,
    } = request;
    let coordinates = coordinates
        .map(|(lat, lng)| Ok::<_, PyErr>((coordinate(&lat)?, coordinate(&lng)?)))
        .transpose()?;
    let session = session.borrow();
    let transport = session
        .transport
        .lock()
        .map_err(|_| PyRuntimeError::new_err("GeoNames client lock is poisoned"))?
        .as_ref()
        .cloned()
        .ok_or_else(|| PyValueError::new_err("GeoNames client is closed"))?;
    let path = session.cache_name.clone();
    let days = session.days;
    drop(session);
    let transport = transport.with_request_endpoints(&search, &timezone);
    let (family, endpoint, operation) = if coordinates.is_some() {
        ("timezone", timezone, "lookup ")
    } else {
        ("search", search, "")
    };
    log(
        py,
        "debug",
        &format!("GeoNames {family} {operation}endpoint=%s"),
        &[Value::String(endpoint.clone())],
    )?;
    let result = py.detach(move || {
        let mut client =
            FetchGeonames::new(&city, &country, &username, days, Some(&path), &transport);
        match coordinates {
            Some((lat, lng)) => client.get_timezone_fields(&lat, &lng),
            None => client.get_serialized_fields(),
        }
    });
    match result {
        Ok(fields) => Ok(fields),
        Err(kerykeion_core::foundation::error::KerykeionError::NetworkError(message)) => {
            log(
                py,
                "error",
                &format!("GeoNames {family} network error for %s: %s"),
                &[Value::String(endpoint), Value::String(message)],
            )?;
            Ok(Vec::new())
        }
        Err(error) => Err(crate::errors::native_error(error, &[])),
    }
}

fn coordinate(value: &Bound<'_, PyAny>) -> PyResult<String> {
    use kerykeion_core::foundation::utilities::DegreeInput;
    if let Ok(text) = value.cast::<PyString>() {
        return text.extract();
    }
    let value = if value.is_instance_of::<PyBool>() {
        DegreeInput::Boolean(value.extract()?)
    } else if value.is_instance_of::<PyInt>() {
        DegreeInput::Integer(value.extract()?)
    } else if value.is_instance_of::<PyFloat>() {
        DegreeInput::Float(value.extract()?)
    } else {
        return Err(PyTypeError::new_err(
            "GeoNames coordinates must be strings, integers or floats",
        ));
    };
    Ok(value.display())
}

fn fields_to_dict<'py>(py: Python<'py>, fields: &LocationFields) -> PyResult<Bound<'py, PyAny>> {
    let result = PyDict::new(py);
    for (key, value) in fields {
        result.set_item(key, pythonize::pythonize(py, value)?)?;
    }
    Ok(result.into_any())
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn geonames_lookup<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let required = [
        "session", "city", "country", "username", "search", "timezone",
    ];
    let accepted = [
        "session",
        "city",
        "country",
        "username",
        "search",
        "timezone",
        "coordinates",
    ];
    let options =
        crate::convert::request::extract::<LookupRequest<'_>>(py, request, &accepted, &required)?;
    fields_to_dict(py, &self::request(py, options)?)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<GeonamesSession>()?;
    module.add_function(wrap_pyfunction!(geonames_default_cache_name, module)?)?;
    module.add_function(wrap_pyfunction!(geonames_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(geonames_close, module)?)?;
    module.add_function(wrap_pyfunction!(geonames_cache_path, module)?)?;
    module.add_function(wrap_pyfunction!(geonames_lookup, module)?)?;
    Ok(())
}
