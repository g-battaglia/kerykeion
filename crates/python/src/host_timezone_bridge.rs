//! Python timezone boundary objects over the native host TZif service.
//!
//! Reads live `zoneinfo.TZPATH` and retains the immutable installed `tzdata`
//! resource location. Native code owns lookup, parsing and offset policy;
//! Python retains canonical exception, datetime and timezone boundary types.
use std::path::PathBuf;

use kerykeion_core::foundation::host_timezone::{
    HostTimezone, HostTimezoneError, HostTimezonePaths,
};
use pyo3::exceptions::{PyModuleNotFoundError, PyOSError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBytes, PyDict};

mod timezone_input;
pub(crate) use timezone_input::{
    datetime_snapshots, datetime_snapshots_with_paths, timezone_safe as resolve_safe_zone,
};

/// Installed package resources do not change within the running interpreter.
/// Absence is retained as well, without retrying a failed import on each call.
static TZDATA_DIRECTORY: PyOnceLock<Option<PathBuf>> = PyOnceLock::new();

/// Read live Python path configuration and optional package resources.
///
/// Resource discovery is boundary IO. A missing `tzdata` import means no final
/// fallback; unrelated resource failures propagate. Public TZPATH stays live at
/// each entry; immutable package discovery (including absence) is retained once.
pub(crate) fn python_paths(py: Python<'_>) -> PyResult<HostTimezonePaths> {
    let directories = py
        .import("zoneinfo")?
        .getattr("TZPATH")?
        .try_iter()?
        .map(|path| path?.extract::<String>().map(PathBuf::from))
        .collect::<PyResult<Vec<_>>>()?;
    let package_fallback = TZDATA_DIRECTORY
        .get_or_try_init(py, || -> PyResult<Option<PathBuf>> {
            match py.import("tzdata") {
                Ok(package) => Ok(package
                    .filename()?
                    .extract::<PathBuf>()?
                    .parent()
                    .map(|parent| parent.join("zoneinfo"))),
                Err(error) if error.is_instance_of::<PyModuleNotFoundError>(py) => {
                    if error
                        .value(py)
                        .getattr("name")?
                        .extract::<Option<String>>()?
                        .as_deref()
                        == Some("tzdata")
                    {
                        Ok(None)
                    } else {
                        Err(error)
                    }
                }
                Err(error) => Err(error),
            }
        })?
        .clone();
    Ok(HostTimezonePaths {
        directories,
        package_fallback,
        ignored_relative: vec![],
    })
}

/// Resolve a typed public timezone key with one already captured path order.
/// Failures keep the ordinary safe-timezone wrapper and original lookup cause.
pub(crate) fn resolve_safe_host_zone(
    py: Python<'_>,
    name: &str,
    paths: &HostTimezonePaths,
) -> PyResult<kerykeion_core::foundation::host_timezone::HostTimezone> {
    paths.resolve(name).map_err(|cause| {
        let cause = timezone_error(py, cause);
        crate::canonical::application_error(
            py,
            &kerykeion_core::foundation::time::timezone_admission::diagnostic(
                &kerykeion_core::foundation::utilities::python_repr_str(name),
            ),
            Some(cause),
        )
    })
}

/// Project neutral lookup failures to canonical Python classes and messages.
///
/// Missing keys use the runtime's `ZoneInfoNotFoundError`, malformed keys use
/// `ValueError`, unreadable files retain OS exception/errno/filename and invalid
/// TZif retains the canonical boundary parsing diagnostic. An accepted boundary
/// parse never overrides a native refusal. The public safe wrapper is separate.
fn timezone_error(py: Python<'_>, error: HostTimezoneError) -> PyErr {
    match error {
        HostTimezoneError::InvalidKey(message) | HostTimezoneError::InvalidData(message) => {
            PyValueError::new_err(message)
        }
        HostTimezoneError::Io { error, path } => match error.raw_os_error() {
            Some(code) => match py
                .import("os")
                .and_then(|m| m.getattr("strerror"))
                .and_then(|f| f.call1((code,)))
                .and_then(|message| message.extract::<String>())
            {
                Ok(message) => {
                    PyOSError::new_err((code, message, path.to_string_lossy().into_owned()))
                }
                Err(boundary_error) => boundary_error,
            },
            None => error.into(),
        },
        HostTimezoneError::InvalidTzif { message, bytes } => {
            // Canonical ZoneInfo is used only to project the error from these
            // exact already-selected bytes. An accepted boundary parse never
            // substitutes for the native reader's explicit refusal.
            let boundary = (|| -> PyResult<()> {
                let stream = py
                    .import("io")?
                    .getattr("BytesIO")?
                    .call1((PyBytes::new(py, &bytes),))?;
                py.import("zoneinfo")?
                    .getattr("ZoneInfo")?
                    .getattr("from_file")?
                    .call1((stream,))?;
                Ok(())
            })();
            boundary
                .err()
                .unwrap_or_else(|| PyValueError::new_err(message))
        }
        HostTimezoneError::NotFound(key) => match py
            .import("zoneinfo")
            .and_then(|module| module.getattr("ZoneInfoNotFoundError"))
            .and_then(|class| class.call1((format!("No time zone found with key {key}"),)))
        {
            Ok(value) => PyErr::from_value(value),
            Err(error) => error,
        },
    }
}

/// Native timezone lookup metadata and UTC offset for focused runtime evidence.
///
/// A provided path list replaces Python configuration, with an optional final
/// package directory; absent paths read current `TZPATH`. Seconds are a signed
/// UTC Unix timestamp. No canonical `ZoneInfo` cache affects this explicit probe.
#[pyfunction]
#[pyo3(signature = (*, key, unix_seconds = 0, paths = None, package_fallback = None))]
pub(super) fn host_timezone_probe<'py>(
    py: Python<'py>,
    key: &str,
    unix_seconds: i64,
    paths: Option<Vec<String>>,
    package_fallback: Option<String>,
) -> PyResult<Bound<'py, PyDict>> {
    let config = match paths {
        Some(paths) => HostTimezonePaths {
            directories: paths.into_iter().map(PathBuf::from).collect(),
            package_fallback: package_fallback.map(PathBuf::from),
            ignored_relative: vec![],
        },
        None => python_paths(py)?,
    };
    let zone = config
        .resolve(key)
        .map_err(|error| timezone_error(py, error))?;
    let offset = zone
        .offset_at(unix_seconds)
        .map_err(|error| timezone_error(py, error))?;
    let result = PyDict::new(py);
    result.set_item("path", zone.path.to_string_lossy().as_ref())?;
    result.set_item("version", &zone.data_version)?;
    result.set_item("seconds", offset.seconds)?;
    result.set_item("abbreviation", offset.abbreviation)?;
    result.set_item("bytes", PyBytes::new(py, zone.tzif_bytes()))?;
    result.set_item(
        "paths",
        config
            .directories
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
    )?;
    result.set_item(
        "package_fallback",
        config
            .package_fallback
            .map(|p| p.to_string_lossy().into_owned()),
    )?;
    Ok(result)
}

/// Resolve an IANA key natively and construct a canonical uncached boundary ZoneInfo.
///
/// Native lookup reads live host/package paths and parses TZif. `from_file`
/// consumes those exact bytes; its objects deliberately do not enter the opaque
/// CPython cache. Public timezone cache identity is not part of this service.
#[pyfunction]
#[pyo3(signature = (*, key))]
pub(super) fn host_timezone_resolve<'py>(
    py: Python<'py>,
    key: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let zone = python_paths(py)?
        .resolve(key)
        .map_err(|error| timezone_error(py, error))?;
    construct_zone(py, key, &zone)
}

/// Construct the canonical boundary object from the already selected TZif bytes.
/// Lookup/configuration and timezone calculations have already run in Rust.
fn construct_zone<'py>(
    py: Python<'py>,
    key: &str,
    zone: &HostTimezone,
) -> PyResult<Bound<'py, PyAny>> {
    let stream = py
        .import("io")?
        .getattr("BytesIO")?
        .call1((PyBytes::new(py, zone.tzif_bytes()),))?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("key", key)?;
    py.import("zoneinfo")?
        .getattr("ZoneInfo")?
        .getattr("from_file")?
        .call((stream,), Some(&kwargs))
}

/// Register typed timezone entries and the native data/configuration probes.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(host_timezone_probe, module)?)?;
    module.add_function(wrap_pyfunction!(host_timezone_resolve, module)?)?;
    timezone_input::register(module)
}
