//! Typed solar-day inputs and canonical public result construction.
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, validate_fields};
use crate::moon_phase_typed::{MoonBackend, public_constant};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::{Result, backend::*, sky::sun_times::*};
use pyo3::{
    exceptions::{
        PyAttributeError, PyIndexError, PyOverflowError, PyRuntimeError, PyTypeError, PyValueError,
    },
    prelude::*,
    types::{PyDict, PyType},
};

pub(crate) struct SolarBackend<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    events: MoonBackend<'a, 'py>,
    twilight: [i32; 3],
}
impl<'a, 'py> SolarBackend<'a, 'py> {
    pub(crate) fn new(
        captured: &'a CapturedEphe<'py>,
        pressure: f64,
        temperature: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            captured,
            events: MoonBackend::for_solar_events(captured, pressure, temperature)?,
            twilight: [
                public_constant(&captured.provider, "BIT_CIVIL_TWILIGHT", 1024)?,
                public_constant(&captured.provider, "BIT_NAUTIC_TWILIGHT", 2048)?,
                public_constant(&captured.provider, "BIT_ASTRO_TWILIGHT", 4096)?,
            ],
        })
    }
}
impl RiseSetService for SolarBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.events.engine_id()
    }
    fn rise_set(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<RiseSetEvents> {
        self.events.rise_set(jd, body, lat, lng)
    }
    fn allows_single_events(&self, searched: [f64; 2]) -> bool {
        self.events.allows_single_events(searched)
    }
    /// The planetary-hours search asks only for the Sun.
    fn next_rise(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<Option<f64>> {
        if body.raw() != 0 {
            return self
                .rise_set(jd, body, lat, lng)
                .map(|events| events.rise_jd);
        }
        self.events.single_event(jd, true, lat, lng)
    }
    fn next_set(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<Option<f64>> {
        if body.raw() != 0 {
            return self
                .rise_set(jd, body, lat, lng)
                .map(|events| events.set_jd);
        }
        self.events.single_event(jd, false, lat, lng)
    }
    fn meridian_transit(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<Option<f64>> {
        self.events.meridian_transit(jd, body, lat, lng)
    }
}
impl EquatorialService for SolarBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.events.engine_id()
    }
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        self.events.solar_equatorial(request.julian_day)
    }
}
impl TwilightService for SolarBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.events.engine_id()
    }
    fn twilight_crossing(
        &self,
        jd: f64,
        kind: TwilightKind,
        rising: bool,
        lat: f64,
        lng: f64,
    ) -> Result<Option<f64>> {
        let (sun, rise, set, _flags) = self.events.solar_parameters();
        let bit = self.twilight[match kind {
            TwilightKind::Civil => 0,
            TwilightKind::Nautical => 1,
            TwilightKind::Astronomical => 2,
        }];
        let result = self.events.raw_rise(
            jd,
            sun,
            if rising { rise } else { set } | bit,
            (lat, lng),
            0.,
            0.,
        );
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                let py = self.captured.provider.py();
                let expected = error.is_instance_of::<PyRuntimeError>(py);
                let malformed = error.is_instance_of::<PyAttributeError>(py)
                    || error.is_instance_of::<PyTypeError>(py)
                    || error.is_instance_of::<PyIndexError>(py)
                    || error.is_instance_of::<PyValueError>(py)
                    || error.is_instance_of::<PyOverflowError>(py);
                if !expected && !malformed {
                    return Err(callback_error(error));
                }
                let logger = crate::diagnostics::python_logger(py, "kerykeion.sun_times.utils")
                    .map_err(callback_error)?;
                let options = PyDict::new(py);
                if malformed {
                    options.set_item("exc_info", true).map_err(callback_error)?;
                }
                logger
                    .call_method(
                        if expected { "debug" } else { "error" },
                        (
                            if expected {
                                "Twilight rise/set unavailable (expected for polar geometry): %s"
                            } else {
                                "Unexpected error in twilight rise/set calculation: %s"
                            },
                            error.value(py),
                        ),
                        Some(&options),
                    )
                    .map_err(callback_error)?;
                Ok(None)
            }
        }
    }
}
pub(crate) fn instant<'py>(py: Python<'py>, text: Option<String>) -> PyResult<Bound<'py, PyAny>> {
    match text {
        None => Ok(py.None().into_bound(py)),
        Some(text) => py
            .import("datetime")?
            .getattr("datetime")?
            .call_method1("fromisoformat", (text,)),
    }
}
fn duration<'py>(py: Python<'py>, micros: Option<i64>) -> PyResult<Bound<'py, PyAny>> {
    let Some(micros) = micros else {
        return Ok(py.None().into_bound(py));
    };
    let fields = PyDict::new(py);
    fields.set_item("microseconds", micros)?;
    py.import("datetime")?
        .getattr("timedelta")?
        .call((), Some(&fields))
}
fn sun_record<'py>(
    py: Python<'py>,
    class: &Bound<'py, PyType>,
    value: SunEvents,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    fields.set_item(
        "sunrise",
        instant(py, value.sunrise.map(|v| v.to_rfc3339()))?,
    )?;
    fields.set_item("sunset", instant(py, value.sunset.map(|v| v.to_rfc3339()))?)?;
    fields.set_item(
        "solar_noon",
        instant(py, value.solar_noon.map(|v| v.to_rfc3339()))?,
    )?;
    let micros = value
        .day_length
        .map(|v| {
            v.num_microseconds().ok_or_else(|| {
                PyValueError::new_err("solar-day duration exceeds microsecond capacity")
            })
        })
        .transpose()?;
    fields.set_item("day_length", duration(py, micros)?)?;
    fields.set_item("is_polar_day", value.is_polar_day)?;
    fields.set_item("is_polar_night", value.is_polar_night)?;
    class.call((), Some(&fields))
}
fn twilight_record<'py>(
    py: Python<'py>,
    class: &Bound<'py, PyType>,
    value: TwilightEvents,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    for (name, value) in [
        ("civil_dawn", value.civil_dawn),
        ("civil_dusk", value.civil_dusk),
        ("nautical_dawn", value.nautical_dawn),
        ("nautical_dusk", value.nautical_dusk),
        ("astronomical_dawn", value.astronomical_dawn),
        ("astronomical_dusk", value.astronomical_dusk),
    ] {
        fields.set_item(name, instant(py, value.map(|v| v.to_rfc3339()))?)?;
    }
    class.call((), Some(&fields))
}
#[pyfunction]
#[pyo3(signature = (*, key))]
fn sun_times_resolve_zone<'py>(
    py: Python<'py>,
    key: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    crate::host_timezone_bridge::resolve_safe_zone(py, key)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SunTimesLocalizeRequest<'py> {
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
    tz: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn sun_times_localize<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SunTimesLocalizeRequest {
        year,
        month,
        day,
        hour,
        minute,
        second,
        tz: bound_tz,
    } = crate::convert::request::extract(
        py,
        request,
        &["year", "month", "day", "hour", "minute", "second", "tz"],
        &["year", "month", "day", "hour", "minute", "second", "tz"],
    )?;
    let tz = &bound_tz;
    let key = tz.getattr("key")?.extract::<String>()?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let value = localize_clock_with_paths(
        SolarWallClock {
            date: [year, month, day],
            time: [hour, minute, second],
            timezone: &key,
        },
        &paths,
    )
    .map_err(|e| core_error(py, e))?;
    let fields = PyDict::new(py);
    fields.set_item("fold", value.fold)?;
    py.import("datetime")?.getattr("datetime")?.call(
        (
            value.year,
            value.month,
            value.day,
            value.hour,
            value.minute,
            value.second,
            0,
            tz,
        ),
        Some(&fields),
    )
}
#[pyfunction]
#[pyo3(signature = (*, year, month, day, tz))]
fn sun_times_midnight(
    py: Python<'_>,
    year: i32,
    month: i32,
    day: i32,
    tz: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let key = tz.getattr("key")?.extract::<String>()?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    midnight_with_services(year, month, day, &key, &SunTimesServices { paths: &paths })
        .map_err(|e| core_error(py, e))
}
#[pyfunction]
#[pyo3(signature = (*, jd))]
fn sun_times_utc<'py>(py: Python<'py>, jd: f64) -> PyResult<Bound<'py, PyAny>> {
    let value = julian_day_to_utc(jd).map_err(|e| core_error(py, e))?;
    instant(py, Some(value.to_rfc3339()))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SunTimesEventsRequest<'py> {
    year: i32,
    month: i32,
    day: i32,
    lat: f64,
    lng: f64,
    tz: Bound<'py, PyAny>,
    class_: Bound<'py, PyType>,
    path: Option<String>,
    pressure: f64,
    temperature: f64,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn sun_times_events<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SunTimesEventsRequest {
        year,
        month,
        day,
        lat,
        lng,
        tz: bound_tz,
        class_: bound_class,
        path,
        pressure,
        temperature,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "year",
            "month",
            "day",
            "lat",
            "lng",
            "tz",
            "class_",
            "path",
            "pressure",
            "temperature",
        ],
        &[
            "year",
            "month",
            "day",
            "lat",
            "lng",
            "tz",
            "class_",
            "path",
            "pressure",
            "temperature",
        ],
    )?;
    let tz = &bound_tz;
    let class = &bound_class;
    let key = tz.getattr("key")?.extract::<String>()?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = SolarBackend::new(&captured, pressure, temperature)?;
    let value = sun_events_with_services(
        SunTimesInput {
            date: [year, month, day],
            latitude: lat,
            longitude: lng,
            timezone: &key,
        },
        &backend,
        &SunTimesServices { paths: &paths },
    )
    .map_err(|e| core_error(py, e))?;
    sun_record(py, class, value)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SunTimesTwilightRequest<'py> {
    year: i32,
    month: i32,
    day: i32,
    lat: f64,
    lng: f64,
    tz: Bound<'py, PyAny>,
    class_: Bound<'py, PyType>,
    path: Option<String>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn sun_times_twilight<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SunTimesTwilightRequest {
        year,
        month,
        day,
        lat,
        lng,
        tz: bound_tz,
        class_: bound_class,
        path,
    } = crate::convert::request::extract(
        py,
        request,
        &["year", "month", "day", "lat", "lng", "tz", "class_", "path"],
        &["year", "month", "day", "lat", "lng", "tz", "class_", "path"],
    )?;
    let tz = &bound_tz;
    let class = &bound_class;
    let key = tz.getattr("key")?.extract::<String>()?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = SolarBackend::new(&captured, 0., 0.)?;
    let value = twilight_events_with_services(
        SunTimesInput {
            date: [year, month, day],
            latitude: lat,
            longitude: lng,
            timezone: &key,
        },
        &backend,
        &SunTimesServices { paths: &paths },
    )
    .map_err(|e| core_error(py, e))?;
    twilight_record(py, class, value)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SunTimesFromDateRequest {
    year: i32,
    month: i32,
    day: i32,
    lat: f64,
    lng: f64,
    key: String,
    path: Option<String>,
    pressure: f64,
    temperature: f64,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn sun_times_from_date<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SunTimesFromDateRequest {
        year,
        month,
        day,
        lat,
        lng,
        key,
        path,
        pressure,
        temperature,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "year",
            "month",
            "day",
            "lat",
            "lng",
            "key",
            "path",
            "pressure",
            "temperature",
        ],
        &[
            "year",
            "month",
            "day",
            "lat",
            "lng",
            "key",
            "path",
            "pressure",
            "temperature",
        ],
    )?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = SolarBackend::new(&captured, pressure, temperature)?;
    let value = SunTimesFactory::from_date_with_services(
        SunTimesInput {
            date: [year, month, day],
            latitude: lat,
            longitude: lng,
            timezone: &key,
        },
        &backend,
        &SunTimesServices { paths: &paths },
    )
    .map_err(|e| core_error(py, e))?;
    let value = serde_json::to_value(value).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let fields = PyDict::new(py);
    for name in [
        "date",
        "timezone",
        "latitude",
        "longitude",
        "sunrise",
        "sunset",
        "solar_noon",
        "day_length",
        "is_polar_day",
        "is_polar_night",
        "civil_dawn",
        "civil_dusk",
        "nautical_dawn",
        "nautical_dusk",
        "astronomical_dawn",
        "astronomical_dusk",
    ] {
        fields.set_item(
            name,
            pythonize::pythonize(py, value.get(name).unwrap_or(&serde_json::Value::Null))?,
        )?;
    }
    validate_fields(py, "SunTimesModel", fields.as_any())
}
/// Register the typed public solar-day factory and utilities.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(sun_times_resolve_zone, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_localize, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_midnight, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_utc, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_events, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_twilight, module)?)?;
    module.add_function(wrap_pyfunction!(sun_times_from_date, module)?)?;
    Ok(())
}
