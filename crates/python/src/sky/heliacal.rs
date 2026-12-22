//! Typed heliacal searches over one captured native owner or public ephemeris callback.

use crate::convert::ephe::{CapturedEphe, CapturedPositions};
use crate::convert::{callback_error, core_error};
use kerykeion_core::backend::session::HeliacalObservingConditions;

use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::backend::{HeliacalEventKind, HeliacalObserver};
use kerykeion_core::sky::heliacal::{
    self as core, EventCode, EventSelection, HeliacalDiagnostic, HeliacalEphemeris, HeliacalEvent,
    HeliacalFailureKind, HeliacalSettings, NumericSequence, ObserverInput, PlanetName,
};
use kerykeion_core::{KerykeionError, foundation::error::Result};
use pyo3::exceptions::{PyAttributeError, PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyBytes, PyDict, PyInt, PyList, PyString, PyTuple, PyType};

/// Retain the optional per-call directory for heliacal searches.
#[pyclass(module = "kerykeion._native")]
struct HeliacalState {
    path: Option<String>,
}

#[pyfunction]
#[pyo3(signature = (*, ephe_path))]
fn heliacal_state(ephe_path: Option<String>) -> HeliacalState {
    HeliacalState { path: ephe_path }
}

static REAL: PyOnceLock<Py<PyType>> = PyOnceLock::new();

fn real(value: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    if value.is_instance_of::<PyBool>() {
        return Ok(None);
    }
    if !value.is_instance_of::<PyInt>() && !value.is_instance_of::<pyo3::types::PyFloat>() {
        let py = value.py();
        let class = REAL.get_or_try_init(py, || -> PyResult<Py<PyType>> {
            Ok(py
                .import("numbers")?
                .getattr("Real")?
                .cast_into::<PyType>()?
                .unbind())
        })?;
        if !value.is_instance(class.bind(py))? {
            return Ok(None);
        }
    }
    match value.extract() {
        Ok(value) => Ok(Some(value)),
        Err(error)
            if error.is_instance_of::<PyTypeError>(value.py())
                || error.is_instance_of::<PyOverflowError>(value.py()) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
fn optional_real(value: &Bound<'_, PyAny>) -> PyResult<Option<Option<f64>>> {
    if value.is_none() {
        Ok(None)
    } else {
        real(value).map(Some)
    }
}
fn numbers(value: &Bound<'_, PyAny>) -> PyResult<NumericSequence> {
    if value.is_none() {
        return Ok(NumericSequence::Missing);
    }
    if !value.is_instance_of::<PyTuple>() && !value.is_instance_of::<PyList>() {
        return Ok(NumericSequence::WrongShape);
    }
    Ok(NumericSequence::Values(
        value
            .try_iter()?
            .map(|value| real(&value?))
            .collect::<PyResult<_>>()?,
    ))
}
fn event_selection(value: &Bound<'_, PyAny>) -> PyResult<EventSelection> {
    if value.is_none() {
        return Ok(EventSelection::Default);
    }
    if value.is_instance_of::<PyString>() || value.is_instance_of::<PyBytes>() {
        return Ok(EventSelection::String);
    }
    let values = value
        .try_iter()?
        .map(|value| {
            let value = value?;
            Ok(EventCode {
                value: if value.is_instance_of::<PyInt>() && !value.is_instance_of::<PyBool>() {
                    value.extract().ok()
                } else {
                    None
                },
                representation: value.repr()?.extract()?,
            })
        })
        .collect::<PyResult<_>>()?;
    Ok(EventSelection::Values(values))
}
fn planet_names(value: &Bound<'_, PyAny>) -> PyResult<Option<Vec<PlanetName>>> {
    if value.is_none() {
        return Ok(None);
    }
    value
        .try_iter()?
        .map(|value| {
            let value = value?;
            Ok(PlanetName {
                text: value.str()?.extract()?,
                representation: value.repr()?.extract()?,
            })
        })
        .collect::<PyResult<Vec<_>>>()
        .map(Some)
}
fn settings(
    atmosphere: [f64; 4],
    viewer: [f64; 6],
    planets: Vec<String>,
    inner_planets: &Bound<'_, PyAny>,
    labels: &Bound<'_, PyDict>,
    codes: [i32; 4],
) -> PyResult<HeliacalSettings> {
    let [rising, setting, evening_first, morning_last] = codes;
    Ok(HeliacalSettings {
        atmosphere,
        viewer,
        planets,
        inner_planets: inner_planets
            .try_iter()?
            .map(|value| value?.extract())
            .collect::<PyResult<_>>()?,
        labels: labels
            .iter()
            .map(|(key, value)| Ok((key.extract()?, value.extract()?)))
            .collect::<PyResult<_>>()?,
        rising,
        setting,
        evening_first,
        morning_last,
    })
}

struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    error_class: Bound<'py, PyAny>,
    hard_errors: Vec<Bound<'py, PyAny>>,
}
impl<'a, 'py> Provider<'a, 'py> {
    fn new(captured: &'a CapturedEphe<'py>) -> PyResult<Self> {
        let py = captured.provider.py();
        let error_class = match captured.provider.getattr("Error") {
            Ok(value) => value,
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {
                py.get_type::<PyValueError>().into_any()
            }
            Err(error) => return Err(error),
        };
        let mut hard_errors = Vec::new();
        for name in [
            "EphemerisRangeError",
            "DataNotFoundError",
            "ConfigurationError",
        ] {
            if let Some(value) = captured.public_optional(name)?
                && value.is_instance_of::<PyType>()
            {
                hard_errors.push(value);
            }
        }
        Ok(Self {
            captured,
            error_class,
            hard_errors,
        })
    }
    fn raw(
        &self,
        jd: f64,
        body: &str,
        code: i32,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> PyResult<Option<f64>> {
        if self.captured.original("heliacal_ut") {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                use kerykeion_core::backend::events::heliacal::{
                    HeliacalConditions, Parameters, convenience,
                };
                let request = convenience(
                    jd,
                    body.to_owned(),
                    code,
                    HeliacalConditions {
                        site: HeliacalObserver {
                            latitude: observer[1],
                            longitude: observer[0],
                            altitude_m: observer[2],
                        },
                        atmosphere: Parameters::Values(&atmosphere),
                        viewer: Parameters::Values(&viewer),
                    },
                )?;
                backend.heliacal_ut_raw(
                    request.day,
                    &request.name,
                    None,
                    request.event,
                    HeliacalObservingConditions {
                        observer: request.site,
                        atmosphere: request.atmosphere,
                        viewer_words: &viewer,
                    },
                    0,
                )
            }) {
                return result?
                    .map(|value| value.map(|value| value.0))
                    .map_err(|error| core_error(self.captured.provider.py(), error));
            }
            return Err(pyo3::exceptions::PyNotImplementedError::new_err(
                "the captured owner has no typed native heliacal service",
            ));
        }
        let result = self.captured.operation("heliacal_ut")?.call1((
            jd,
            (observer[0], observer[1], observer[2]),
            (atmosphere[0], atmosphere[1], atmosphere[2], atmosphere[3]),
            (
                viewer[0], viewer[1], viewer[2], viewer[3], viewer[4], viewer[5],
            ),
            body,
            code,
            0,
        ))?;
        Ok(Some(result.get_item(0)?.extract()?))
    }
}
impl HeliacalEphemeris for Provider<'_, '_> {
    fn find_event(
        &self,
        jd: f64,
        body: &str,
        code: HeliacalEventKind,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> Result<Option<f64>> {
        self.raw(jd, body, code.raw_value(), observer, atmosphere, viewer)
            .map_err(callback_error)
    }
    fn find_event_code(
        &self,
        jd: f64,
        body: &str,
        code: i32,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> Result<Option<f64>> {
        self.raw(jd, body, code, observer, atmosphere, viewer)
            .map_err(callback_error)
    }
    fn classify_error(&self, error: &KerykeionError) -> HeliacalFailureKind {
        let KerykeionError::Callback(error) = error else {
            return if matches!(error, KerykeionError::InvalidValue(_)) {
                HeliacalFailureKind::NoEvent
            } else {
                HeliacalFailureKind::Hard
            };
        };
        if let Some(original) = error.original().downcast_ref::<PyErr>() {
            let py = self.captured.provider.py();
            if !original.is_instance_of::<PyValueError>(py)
                && !original.is_instance(py, &self.error_class)
            {
                return HeliacalFailureKind::Original;
            }
            if self
                .hard_errors
                .iter()
                .any(|class| original.is_instance(py, class))
            {
                HeliacalFailureKind::Hard
            } else {
                HeliacalFailureKind::NoEvent
            }
        } else if error.kind() == kerykeion_core::foundation::error::CallbackKind::InvalidValue {
            HeliacalFailureKind::NoEvent
        } else {
            HeliacalFailureKind::Hard
        }
    }
}
fn session<'a, 'py>(
    captured: &'a CapturedEphe<'py>,
    path: Option<&str>,
) -> PyResult<CapturedPositions<'a, 'py>> {
    let flags = captured.provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
        | captured.provider.getattr("FLG_SPEED")?.extract::<i32>()?;
    match path {
        Some(path) => captured.positions_with_path(
            flags,
            SessionConfiguration::default(),
            Some(std::path::Path::new(path)),
        ),
        None => captured.positions(flags, SessionConfiguration::default()),
    }
}

fn finish<T>(py: Python<'_>, scope: CapturedPositions<'_, '_>, result: PyResult<T>) -> PyResult<T> {
    match (result, scope.finish()) {
        (result, Ok(())) => result,
        (result, Err(cleanup)) => {
            cleanup.set_context(py, result.err());
            Err(cleanup)
        }
    }
}

fn event_model<'py>(
    class: &Bound<'py, PyAny>,
    event: &HeliacalEvent,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(class.py());
    fields.set_item("event_type", &event.event_type)?;
    fields.set_item("julian_day", event.julian_day)?;
    fields.set_item("planet_name", &event.planet_name)?;
    fields.set_item("datestamp", &event.datestamp)?;
    class.call((), Some(&fields))
}
fn seed(value: &Bound<'_, PyAny>) -> PyResult<f64> {
    value
        .extract()
        .map_err(|_| PyValueError::new_err("julian_day must be a finite number"))
}
struct HeliacalObservationArguments<'a, 'py> {
    geopos: &'a Bound<'py, PyAny>,
    atmo: &'a Bound<'py, PyAny>,
    viewer: &'a Bound<'py, PyAny>,
    lat: &'a Bound<'py, PyAny>,
    lng: &'a Bound<'py, PyAny>,
    altitude: &'a Bound<'py, PyAny>,
}

fn prepare(
    jd: &Bound<'_, PyAny>,
    observation: HeliacalObservationArguments<'_, '_>,
    settings: &HeliacalSettings,
) -> PyResult<core::HeliacalRequest> {
    let jd = seed(jd)?;
    let HeliacalObservationArguments {
        geopos,
        atmo,
        viewer,
        lat,
        lng,
        altitude,
    } = observation;
    core::prepare_request(
        jd,
        &numbers(atmo)?,
        &numbers(viewer)?,
        &ObserverInput {
            geopos: numbers(geopos)?,
            latitude: optional_real(lat)?,
            longitude: optional_real(lng)?,
            altitude: optional_real(altitude)?,
        },
        settings,
    )
    .map_err(|error| core_error(lat.py(), error))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct HeliacalNextRequest<'py> {
    state: Bound<'py, HeliacalState>,
    julian_day: Bound<'py, PyAny>,
    body: String,
    geopos: Bound<'py, PyAny>,
    atmo: Bound<'py, PyAny>,
    viewer: Bound<'py, PyAny>,
    lat: Bound<'py, PyAny>,
    lng: Bound<'py, PyAny>,
    altitude: Bound<'py, PyAny>,
    default_atmo: [f64; 4],
    default_observer: [f64; 6],
    planets: Vec<String>,
    inner_planets: Bound<'py, PyAny>,
    labels: Bound<'py, PyDict>,
    rising: i32,
    setting: i32,
    evening_first: i32,
    morning_last: i32,
    model: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn heliacal_next<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let HeliacalNextRequest {
        state,
        julian_day: bound_julian_day,
        body,
        geopos: bound_geopos,
        atmo: bound_atmo,
        viewer: bound_viewer,
        lat: bound_lat,
        lng: bound_lng,
        altitude: bound_altitude,
        default_atmo,
        default_observer,
        planets,
        inner_planets: bound_inner_planets,
        labels: bound_labels,
        rising,
        setting,
        evening_first,
        morning_last,
        model: bound_model,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "state",
            "julian_day",
            "body",
            "geopos",
            "atmo",
            "viewer",
            "lat",
            "lng",
            "altitude",
            "default_atmo",
            "default_observer",
            "planets",
            "inner_planets",
            "labels",
            "rising",
            "setting",
            "evening_first",
            "morning_last",
            "model",
        ],
        &[
            "state",
            "julian_day",
            "body",
            "geopos",
            "atmo",
            "viewer",
            "lat",
            "lng",
            "altitude",
            "default_atmo",
            "default_observer",
            "planets",
            "inner_planets",
            "labels",
            "rising",
            "setting",
            "evening_first",
            "morning_last",
            "model",
        ],
    )?;
    let julian_day = &bound_julian_day;
    let geopos = &bound_geopos;
    let atmo = &bound_atmo;
    let viewer = &bound_viewer;
    let lat = &bound_lat;
    let lng = &bound_lng;
    let altitude = &bound_altitude;
    let inner_planets = &bound_inner_planets;
    let labels = &bound_labels;
    let model = &bound_model;
    let py = request_python;
    let path = state.try_borrow()?.path.clone();
    let settings = settings(
        default_atmo,
        default_observer,
        planets,
        inner_planets,
        labels,
        [rising, setting, evening_first, morning_last],
    )?;
    let request = prepare(
        julian_day,
        HeliacalObservationArguments {
            geopos,
            atmo,
            viewer,
            lat,
            lng,
            altitude,
        },
        &settings,
    )?;
    let captured = CapturedEphe::capture_operations(
        py,
        &["heliacal_ut", "revjul", "calc_ut", "set_ephe_path"],
    )?;
    let scope = session(&captured, path.as_deref())?;
    let result = (|| {
        let provider = Provider::new(&captured)?;
        let event = core::next_prepared(&provider, &request, &body, &settings, Some(&captured))
            .map_err(|error| core_error(py, error))?;
        event_model(model, &event)
    })();
    finish(py, scope, result)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct HeliacalSearchRequest<'py> {
    state: Bound<'py, HeliacalState>,
    julian_day: Bound<'py, PyAny>,
    geopos: Bound<'py, PyAny>,
    count: i64,
    selected_planets: Bound<'py, PyAny>,
    event_types: Bound<'py, PyAny>,
    atmo: Bound<'py, PyAny>,
    viewer: Bound<'py, PyAny>,
    lat: Bound<'py, PyAny>,
    lng: Bound<'py, PyAny>,
    altitude: Bound<'py, PyAny>,
    default_atmo: [f64; 4],
    default_observer: [f64; 6],
    planets: Vec<String>,
    inner_planets: Bound<'py, PyAny>,
    labels: Bound<'py, PyDict>,
    rising: i32,
    setting: i32,
    evening_first: i32,
    morning_last: i32,
    model: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn heliacal_search<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let HeliacalSearchRequest {
        state,
        julian_day: bound_julian_day,
        geopos: bound_geopos,
        count,
        selected_planets: bound_selected_planets,
        event_types: bound_event_types,
        atmo: bound_atmo,
        viewer: bound_viewer,
        lat: bound_lat,
        lng: bound_lng,
        altitude: bound_altitude,
        default_atmo,
        default_observer,
        planets,
        inner_planets: bound_inner_planets,
        labels: bound_labels,
        rising,
        setting,
        evening_first,
        morning_last,
        model: bound_model,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "state",
            "julian_day",
            "geopos",
            "count",
            "selected_planets",
            "event_types",
            "atmo",
            "viewer",
            "lat",
            "lng",
            "altitude",
            "default_atmo",
            "default_observer",
            "planets",
            "inner_planets",
            "labels",
            "rising",
            "setting",
            "evening_first",
            "morning_last",
            "model",
        ],
        &[
            "state",
            "julian_day",
            "geopos",
            "count",
            "selected_planets",
            "event_types",
            "atmo",
            "viewer",
            "lat",
            "lng",
            "altitude",
            "default_atmo",
            "default_observer",
            "planets",
            "inner_planets",
            "labels",
            "rising",
            "setting",
            "evening_first",
            "morning_last",
            "model",
        ],
    )?;
    let julian_day = &bound_julian_day;
    let geopos = &bound_geopos;
    let selected_planets = &bound_selected_planets;
    let event_types = &bound_event_types;
    let atmo = &bound_atmo;
    let viewer = &bound_viewer;
    let lat = &bound_lat;
    let lng = &bound_lng;
    let altitude = &bound_altitude;
    let inner_planets = &bound_inner_planets;
    let labels = &bound_labels;
    let model = &bound_model;
    let py = request_python;
    let path = state.try_borrow()?.path.clone();
    let settings = settings(
        default_atmo,
        default_observer,
        planets,
        inner_planets,
        labels,
        [rising, setting, evening_first, morning_last],
    )?;
    let request = prepare(
        julian_day,
        HeliacalObservationArguments {
            geopos,
            atmo,
            viewer,
            lat,
            lng,
            altitude,
        },
        &settings,
    )?;
    let planets = planet_names(selected_planets)?;
    let event_types = event_selection(event_types)?;
    let selection = core::prepare_search(count, planets.as_deref(), &event_types, &settings)
        .map_err(|error| core_error(py, error))?;
    if selection.is_zero_count() {
        return Ok(PyList::empty(py).into_any());
    }
    let captured = CapturedEphe::capture_operations(
        py,
        &["heliacal_ut", "revjul", "calc_ut", "set_ephe_path"],
    )?;
    let scope = session(&captured, path.as_deref())?;
    let result = (|| {
        let provider = Provider::new(&captured)?;
        let logger = crate::diagnostics::python_logger(py, "kerykeion.heliacal.factory")?;
        let enabled: bool = logger.call_method1("isEnabledFor", (10,))?.extract()?;
        let diagnostic = |event: &HeliacalDiagnostic| {
            logger
                .call_method1(
                    "debug",
                    (
                        "Skipping %s %s: %s",
                        &event.planet,
                        &event.event_type,
                        &event.message,
                    ),
                )
                .map(|_| ())
                .map_err(callback_error)
        };
        let events = core::search_selection(
            &provider,
            &request,
            &selection,
            &settings,
            Some(&captured),
            if enabled { Some(&diagnostic) } else { None },
        )
        .map_err(|error| core_error(py, error))?;
        let values = PyList::empty(py);
        for event in events {
            values.append(event_model(model, &event)?)?;
        }
        Ok(values.into_any())
    })();
    finish(py, scope, result)
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<HeliacalState>()?;
    module.add_function(wrap_pyfunction!(heliacal_state, module)?)?;
    module.add_function(wrap_pyfunction!(heliacal_next, module)?)?;
    module.add_function(wrap_pyfunction!(heliacal_search, module)?)?;
    Ok(())
}
