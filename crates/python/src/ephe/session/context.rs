//! Typed resource scopes for the documented public ephemeris contexts.
use crate::convert::ephe::{CapturedEphe, CapturedScope, EphemerisHandle};
use kerykeion_core::backend::session::configuration::{SessionConfiguration, SessionScope};
use pyo3::{
    exceptions::{PyAttributeError, PyException, PyRuntimeError, PyValueError},
    prelude::*,
};
use std::path::{Path, PathBuf};

/// An admitted call owns its configuration and one native resource lease.
#[pyclass(unsendable)]
struct SessionContext {
    inputs: Option<(SessionConfiguration, Option<PathBuf>, Option<String>)>,
    scope: Option<CapturedScope>,
}

/// Wait for the active session without retaining the GIL.
pub(crate) fn enter_read(py: Python<'_>) -> PyResult<Option<SessionScope>> {
    py.detach(SessionScope::enter_read)
        .map_err(|error| crate::convert::core_error(py, error))
}

fn flag(captured: &CapturedEphe<'_>, name: &str) -> PyResult<i32> {
    captured
        .public_optional(name)?
        .ok_or_else(|| {
            PyAttributeError::new_err(format!("ephemeris provider has no attribute '{name}'"))
        })?
        .extract()
}

/// Reset the same captured provider, then reapply any captured Lib mode.
fn reset(captured: &CapturedEphe<'_>, prior: Option<PyErr>) -> PyResult<()> {
    let py = captured.provider.py();
    if let Some(cleanup) = captured.session_cleanup()? {
        return cleanup.finish_with_context(py, prior);
    }
    let result = reset_native(captured);
    result.inspect_err(|error| {
        if let Some(prior) = prior {
            error.set_context(py, Some(prior));
        }
    })
}

/// Built-in cleanup uses the same native owner without a Python callback.
fn reset_native(captured: &CapturedEphe<'_>) -> PyResult<()> {
    let handle = captured.provider.cast::<EphemerisHandle>()?;

    // Preserve cleanup error precedence: a failed native reset must not
    // publish a successfully reset facade configuration.
    handle.get().reset_position_context();
    Ok(())
}

fn enter<'py>(
    py: Python<'py>,
    mut options: SessionConfiguration,
    path: Option<PathBuf>,
    shape_error: Option<String>,
) -> PyResult<(CapturedScope, i32)> {
    let captured = CapturedEphe::capture(py)?;
    if let Some(message) = options
        .validate(false)
        .err()
        .or(shape_error)
        .or_else(|| options.validate(true).err())
    {
        let scope = py
            .detach(SessionScope::enter)
            .map_err(|error| crate::convert::core_error(py, error))?;
        let original = PyValueError::new_err(message);
        let result = reset(&captured, Some(original.clone_ref(py)));
        drop(scope);
        return match result {
            Ok(()) => Err(original),
            Err(cleanup) => Err(cleanup),
        };
    }
    options.apply_default_sidereal_mode();
    let mut flags = flag(&captured, "FLG_SWIEPH")? | flag(&captured, "FLG_SPEED")?;
    let frame = match options.perspective_type.as_deref() {
        Some("True Geocentric") => Some("FLG_TRUEPOS"),
        Some("Heliocentric") => Some("FLG_HELCTR"),
        Some("Barycentric") => Some("FLG_BARYCTR"),
        Some("Topocentric") => Some("FLG_TOPOCTR"),
        _ => None,
    };
    if let Some(frame) = frame {
        flags |= flag(&captured, frame)?;
    }
    if options.zodiac_type.as_deref() == Some("Sidereal") {
        flags |= flag(&captured, "FLG_SIDEREAL")?;
    }
    let positions = captured.positions_with_path(flags, options.clone(), path.as_deref())?;
    if let Ok(handle) = captured.provider.cast::<EphemerisHandle>()
        && let Err(original) = handle.get().begin_position_context(options)
    {
        return Err(positions.finish_after(original));
    }
    Ok((positions.into_scope(), flags))
}

#[pymethods]
impl SessionContext {
    fn __enter__(slf: &Bound<'_, Self>) -> PyResult<i32> {
        let py = slf.py();
        let (options, path, shape_error) =
            slf.try_borrow_mut()?.inputs.take().ok_or_else(|| {
                PyRuntimeError::new_err("ephemeris session context is already entered or closed")
            })?;
        let (scope, flags) = enter(py, options, path, shape_error)?;
        slf.try_borrow_mut()?.scope = Some(scope);
        Ok(flags)
    }

    fn __exit__(
        slf: &Bound<'_, Self>,
        _class: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
        _traceback: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let scope = slf.try_borrow_mut()?.scope.take();
        if let Some(scope) = scope {
            let prior = (!value.is_none()).then(|| PyErr::from_value(value.clone()));
            scope.finish(slf.py(), prior)?;
        }
        Ok(false)
    }
}

/// Construct a public scope from an already converted factory configuration.
pub(crate) fn session<'py>(
    py: Python<'py>,
    options: SessionConfiguration,
    path: Option<PathBuf>,
) -> PyResult<Bound<'py, PyAny>> {
    Ok(Py::new(
        py,
        SessionContext {
            inputs: Some((options, path, None)),
            scope: None,
        },
    )?
    .into_bound(py)
    .into_any())
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EpheSessionRequest {
    zodiac_type: Option<String>,
    #[pyo3(default = None)]
    sidereal_mode: Option<String>,
    #[pyo3(default = None)]
    custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    custom_ayanamsa_ayan_t0: Option<f64>,
    #[pyo3(default = None)]
    perspective_type: Option<String>,
    #[pyo3(default = None)]
    topo: Option<Vec<f64>>,
    #[pyo3(default = None)]
    ephe_path: Option<PathBuf>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_session<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let EpheSessionRequest {
        zodiac_type,
        sidereal_mode,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        perspective_type,
        topo,
        ephe_path,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "zodiac_type",
            "sidereal_mode",
            "custom_ayanamsa_t0",
            "custom_ayanamsa_ayan_t0",
            "perspective_type",
            "topo",
            "ephe_path",
        ],
        &["zodiac_type"],
    )?;
    let shape_error = (perspective_type.as_deref() == Some("Topocentric")
        && topo.as_ref().is_some_and(|values| values.len() != 3))
    .then(|| "topo must contain three finite numbers: (lng, lat, altitude_m)".into());
    let options = SessionConfiguration {
        zodiac_type,
        sidereal_mode,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        perspective_type,
        topo: topo
            .and_then(|values| <[f64; 3]>::try_from(values).ok())
            .map(|[longitude, latitude, altitude]| (longitude, latitude, altitude)),
    };
    Ok(Py::new(
        py,
        SessionContext {
            inputs: Some((options, ephe_path, shape_error)),
            scope: None,
        },
    )?
    .into_bound(py)
    .into_any())
}

#[pyfunction]
fn ephe_reset_session(py: Python<'_>) -> PyResult<()> {
    reset(&CapturedEphe::capture(py)?, None)
}

/// Build the canonical public configuration from the native frame snapshot.
/// Values are copied once; the frozen dataclass initializer does no calculation.
pub(crate) fn configuration_model<'py>(
    py: Python<'py>,
    options: &SessionConfiguration,
    path: Option<&Path>,
) -> PyResult<Bound<'py, PyAny>> {
    use pyo3::types::PyType;
    let class = py
        .import("kerykeion.ephemeris_backend.backend")?
        .getattr("EphemerisSessionConfig")?
        .cast_into::<PyType>()?;
    let fields = [
        (
            "zodiac_type",
            options.zodiac_type.as_deref().into_pyobject(py)?.into_any(),
        ),
        (
            "sidereal_mode",
            options
                .sidereal_mode
                .as_deref()
                .into_pyobject(py)?
                .into_any(),
        ),
        (
            "custom_ayanamsa_t0",
            options.custom_ayanamsa_t0.into_pyobject(py)?.into_any(),
        ),
        (
            "custom_ayanamsa_ayan_t0",
            options
                .custom_ayanamsa_ayan_t0
                .into_pyobject(py)?
                .into_any(),
        ),
        (
            "perspective_type",
            options
                .perspective_type
                .as_deref()
                .into_pyobject(py)?
                .into_any(),
        ),
        ("topo", options.topo.into_pyobject(py)?.into_any()),
        (
            "ephe_path",
            path.map(Path::as_os_str).into_pyobject(py)?.into_any(),
        ),
    ];
    let keywords = pyo3::types::PyDict::new(py);
    for (name, value) in fields {
        keywords.set_item(name, value)?;
    }
    class.call((), Some(&keywords))
}

/// Cleanup is either the selected native service or one documented callback.
pub(crate) enum TraceCleanup {
    Native(crate::ephe_trace_typed::TraceScope),
    Callback {
        token: Py<PyAny>,
        reset: Option<Py<PyAny>>,
    },
}

impl TraceCleanup {
    pub(crate) fn finish(self, py: Python<'_>) -> PyResult<()> {
        match self {
            Self::Native(scope) => scope.finish(py).map(|_| ()),
            Self::Callback { token, reset } => match reset {
                Some(reset) => reset.call1(py, (token.bind(py),)).map(|_| ()),
                None => Err(PyAttributeError::new_err(
                    "ephemeris provider has no attribute 'reset_tracing'",
                )),
            },
        }
    }
}

/// A trace context owns one actual generation or an opaque caller token.
#[pyclass(unsendable)]
struct TraceContext {
    enabled: bool,
    entered: bool,
    cleanup: Option<TraceCleanup>,
}

#[pymethods]
impl TraceContext {
    fn __enter__(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        let py = slf.py();
        let enabled = {
            let mut state = slf.try_borrow_mut()?;
            if state.entered {
                return Err(PyRuntimeError::new_err(
                    "ephemeris trace context is already entered",
                ));
            }
            state.entered = true;
            state.enabled
        };
        if !enabled {
            return Ok(py.None());
        }
        let captured = CapturedEphe::capture(py)?;
        let start = captured.public_optional("start_tracing")?;
        let reset = captured.public_optional("reset_tracing")?;
        let native_start = start.as_ref().is_some_and(|start| {
            crate::convert::ephe::original_native_operation(
                &captured.provider,
                start,
                "start_tracing",
            )
        });
        let native_reset = reset.as_ref().is_some_and(|reset| {
            crate::convert::ephe::original_native_operation(
                &captured.provider,
                reset,
                "reset_tracing",
            )
        });
        let started = if native_start {
            crate::ephe_trace_typed::begin(py, captured.provider.cast::<EphemerisHandle>()?.get())
                .and_then(|scope| {
                    let token = scope.generation().into_pyobject(py)?.into_any().unbind();
                    let cleanup = if native_reset {
                        TraceCleanup::Native(scope)
                    } else {
                        TraceCleanup::Callback {
                            token: token.clone_ref(py),
                            reset: reset.map(Bound::unbind),
                        }
                    };
                    Ok((token, Some(cleanup)))
                })
        } else {
            match start {
                Some(start) => start.call0().map(|token| {
                    let token = token.unbind();
                    let cleanup = (!token.is_none(py)).then(|| TraceCleanup::Callback {
                        token: token.clone_ref(py),
                        reset: reset.map(Bound::unbind),
                    });
                    (token, cleanup)
                }),
                None => Ok((py.None(), None)),
            }
        };
        let (token, cleanup) = match started {
            Ok(started) => started,
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => (py.None(), None),
            Err(error) => return Err(error),
        };
        slf.try_borrow_mut()?.cleanup = cleanup;
        Ok(token)
    }

    fn __exit__(
        slf: &Bound<'_, Self>,
        _class: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
        _traceback: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let py = slf.py();
        // Release the context borrow before any public callback is invoked.
        let cleanup = slf.try_borrow_mut()?.cleanup.take();
        let result = cleanup.map_or(Ok(()), |cleanup| cleanup.finish(py));
        if let Err(error) = result
            && !error.is_instance_of::<PyException>(py)
        {
            if !value.is_none() {
                error.set_context(py, Some(PyErr::from_value(value.clone())));
            }
            return Err(error);
        }
        Ok(false)
    }
}

/// Scope a documented caller tracing token; disabled engines acquire nothing.
pub(crate) fn trace<'py>(py: Python<'py>, enabled: bool) -> PyResult<Bound<'py, PyAny>> {
    Ok(Py::new(
        py,
        TraceContext {
            enabled,
            entered: false,
            cleanup: None,
        },
    )?
    .into_bound(py)
    .into_any())
}

#[pyfunction]
fn ephe_trace(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    Ok(Py::new(
        py,
        TraceContext {
            enabled: true,
            entered: false,
            cleanup: None,
        },
    )?
    .into_bound(py)
    .into_any())
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_session, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_reset_session, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_trace, module)?)?;
    Ok(())
}
