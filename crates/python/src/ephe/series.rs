//! Typed public series configuration, shared subject execution and output models.
use crate::convert::{
    birth::BirthArguments,
    callback_error, core_error,
    ephe::CapturedEphe,
    models::{is_installed_model, is_installed_output, project},
    subject::{point_fields, subject_model},
    validate_fields, validate_model,
};
use chrono::{DateTime, Datelike, Timelike, Utc};
use kerykeion_core::{
    KerykeionError,
    foundation::{
        host_timezone::{HostTimezone, HostTimezonePaths},
        models::{ChartPoint, Subject},
        utilities::{available_points, houses_list},
    },
    techniques::ephemeris::{self, SampleInstant, SeriesBound, SeriesGridRequest},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyIterator, PyList, PyType},
};

fn grid_error(py: Python<'_>, error: KerykeionError) -> PyErr {
    match error {
        KerykeionError::InvalidDateTime(message) => {
            pyo3::exceptions::PyValueError::new_err(message)
        }
        error => core_error(py, error),
    }
}

fn wall_time_information(py: Python<'_>, message: &str) -> Result<(), KerykeionError> {
    crate::diagnostics::python_logger(py, "kerykeion.utilities")
        .and_then(|logger| logger.call_method1("info", (message,)))
        .map(|_| ())
        .map_err(callback_error)
}

fn utc_datetime<'py>(py: Python<'py>, value: DateTime<Utc>) -> PyResult<Bound<'py, PyAny>> {
    let module = py.import("datetime")?;
    let timezone = module.getattr("timezone")?.getattr("utc")?;
    module.getattr("datetime")?.call1((
        value.year(),
        value.month(),
        value.day(),
        value.hour(),
        value.minute(),
        value.second(),
        value.nanosecond() / 1000,
        timezone,
    ))
}
fn bound(wall: chrono::NaiveDateTime, utc: Option<DateTime<Utc>>) -> SeriesBound {
    utc.map(SeriesBound::Instant)
        .unwrap_or(SeriesBound::Wall(wall))
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct SeriesInitRequest<'py> {
    start: Bound<'py, PyAny>,
    end: Bound<'py, PyAny>,
    kind: String,
    step: i64,
    lat: f64,
    lng: f64,
    tz_str: String,
    is_dst: Option<bool>,
    zodiac_type: pyo3::pybacked::PyBackedStr,
    sidereal_mode: Option<String>,
    houses_system_identifier: String,
    perspective_type: String,
    max_days: Option<i64>,
    max_hours: Option<i64>,
    max_minutes: Option<i64>,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
    active_points: Option<Vec<String>>,
    active_fixed_stars: Option<Vec<String>>,
    altitude: Option<f64>,
    calculate_dignities: bool,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn ephemeris_series_initialize<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let keys = [
        "start",
        "end",
        "kind",
        "step",
        "lat",
        "lng",
        "tz_str",
        "is_dst",
        "zodiac_type",
        "sidereal_mode",
        "houses_system_identifier",
        "perspective_type",
        "max_days",
        "max_hours",
        "max_minutes",
        "custom_ayanamsa_t0",
        "custom_ayanamsa_ayan_t0",
        "active_points",
        "active_fixed_stars",
        "altitude",
        "calculate_dignities",
    ];
    let SeriesInitRequest {
        start,
        end,
        kind,
        step,
        lat,
        lng,
        tz_str,
        is_dst,
        zodiac_type,
        sidereal_mode,
        houses_system_identifier,
        perspective_type,
        max_days,
        max_hours,
        max_minutes,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        active_points,
        active_fixed_stars,
        altitude,
        calculate_dignities,
    } = crate::convert::request::extract(py, request, &keys, &keys)?;
    ephemeris::validate_grid_step(step).map_err(|error| grid_error(py, error))?;
    let zodiac = kerykeion_core::foundation::utilities::normalize_zodiac_type(zodiac_type.as_str())
        .map_err(|error| core_error(py, error))?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let zone = crate::host_timezone_bridge::resolve_safe_host_zone(py, &tz_str, &paths)?;
    let dates = crate::host_timezone_bridge::datetime_snapshots_with_paths(
        &[start.clone(), end.clone()],
        &paths,
    )?;
    let start_value = &dates[0];
    let end_value = &dates[1];
    let grid = SeriesGridRequest {
        start: bound(start_value.wall, start_value.utc),
        end: bound(end_value.wall, end_value.utc),
        step_type: kind.clone(),
        step,
        longitude: lng,
        timezone: tz_str.clone(),
        is_dst: is_dst.unwrap_or_default(),
        max_days,
        max_hours,
        max_minutes,
    };
    let dates = ephemeris::build_grid_with_dst_using(
        &grid,
        is_dst,
        |_| Ok(std::sync::Arc::new(zone)),
        &|message| wall_time_information(py, message),
        &mut |message| {
            py.import("logging")
                .and_then(|m| m.call_method1("warning", (message,)))
                .map(|_| ())
                .map_err(callback_error)
        },
    )
    .map_err(|error| grid_error(py, error))?;
    let fields = PyDict::new(py);
    fields.set_item("start_datetime", start)?;
    fields.set_item("end_datetime", end)?;
    fields.set_item("step_type", kind)?;
    fields.set_item("step", step)?;
    fields.set_item("lat", lat)?;
    fields.set_item("lng", lng)?;
    fields.set_item("altitude", altitude)?;
    fields.set_item("calculate_dignities", calculate_dignities)?;
    fields.set_item("tz_str", tz_str)?;
    fields.set_item("is_dst", is_dst)?;
    fields.set_item("zodiac_type", zodiac.as_str())?;
    fields.set_item("sidereal_mode", sidereal_mode)?;
    fields.set_item("houses_system_identifier", houses_system_identifier)?;
    fields.set_item("perspective_type", perspective_type)?;
    fields.set_item("custom_ayanamsa_t0", custom_ayanamsa_t0)?;
    fields.set_item("custom_ayanamsa_ayan_t0", custom_ayanamsa_ayan_t0)?;
    fields.set_item("active_points", active_points)?;
    fields.set_item("active_fixed_stars", active_fixed_stars)?;
    fields.set_item("max_days", max_days)?;
    fields.set_item("max_hours", max_hours)?;
    fields.set_item("max_minutes", max_minutes)?;
    fields.set_item(
        "dates_list",
        PyList::new(
            py,
            dates
                .into_iter()
                .map(|date| utc_datetime(py, date.utc))
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    Ok(fields)
}

fn output_model(
    as_model: bool,
    result_type: Option<Bound<'_, PyType>>,
) -> PyResult<Option<Bound<'_, PyType>>> {
    if !as_model {
        return Ok(None);
    }
    result_type.map(Some).ok_or_else(|| {
        pyo3::exceptions::PyTypeError::new_err("Missing result_type for model output")
    })
}

struct SeriesSettings {
    birth: BirthArguments,
    is_dst: Option<bool>,
}

impl SeriesSettings {
    fn read(factory: &Bound<'_, PyAny>) -> PyResult<Self> {
        let get = |name| factory.getattr(name);
        let birth = BirthArguments {
            name: "Now".into(),
            year: None,
            month: None,
            day: None,
            hour: None,
            minute: None,
            seconds: Some(0),
            city: Some("Placeholder".into()),
            nation: Some("Placeholder".into()),
            lng: Some(get("lng")?.extract()?),
            lat: Some(get("lat")?.extract()?),
            altitude: get("altitude")?.extract()?,
            tz_str: Some(get("tz_str")?.extract()?),
            zodiac_type: get("zodiac_type")?.extract()?,
            sidereal_mode: get("sidereal_mode")?.extract()?,
            houses_system_identifier: get("houses_system_identifier")?.extract()?,
            perspective_type: get("perspective_type")?.extract()?,
            custom_ayanamsa_t0: get("custom_ayanamsa_t0")?.extract()?,
            custom_ayanamsa_ayan_t0: get("custom_ayanamsa_ayan_t0")?.extract()?,
            active_points: get("active_points")?.extract()?,
            active_fixed_stars: get("active_fixed_stars")?.extract()?,
            calculate_dignities: get("calculate_dignities")?.extract()?,
            online: false,
            geonames_username: None,
            cache_expire_after_days:
                kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
            is_dst: None,
            lmt_offset_seconds: None,
            calculate_lunar_phase: true,
            calculate_nakshatra: false,
            nakshatra_ayanamsa: None,
            calculate_gauquelin: false,
            calculate_nutation: false,
            calculate_local_space: false,
            suppress_geonames_warning: false,
        };
        Ok(Self {
            birth,
            is_dst: get("is_dst")?.extract()?,
        })
    }

    fn include_stars(&self) -> bool {
        self.birth
            .active_fixed_stars
            .as_ref()
            .is_some_and(|stars| !stars.is_empty())
    }
}

/// Calculate every configured sample, then project them in order.
///
/// All dates are resolved before the first calculation. With the unchanged
/// native service and installed models, each sample is projected before the
/// next one and only one native subject is alive at a time. Otherwise every
/// calculation precedes the first projection, because Python code could observe
/// the order: a replaced provider or model, or a logging handler that receives a
/// message for each sample. The debug trace, a polar site and a first sample with
/// a diagnostic announce such messages. A message that only a later sample logs
/// runs between two projections: a model replaced by its handler applies from
/// that sample. Calculation errors precede projection errors in both.
fn project_samples<'py>(
    factory: &Bound<'py, PyAny>,
    uses_installed_models: impl FnOnce() -> PyResult<bool>,
    mut project: impl FnMut(SampleInstant, &Subject, bool) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyList>> {
    let py = factory.py();
    let dates = factory.getattr("dates_list")?.cast_into::<PyList>()?;
    let settings = SeriesSettings::read(factory)?;
    let date_values = dates.iter().collect::<Vec<_>>();
    if date_values.is_empty() {
        return Ok(PyList::empty(py));
    }
    let options = &settings.birth;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let zone = crate::host_timezone_bridge::resolve_safe_host_zone(
        py,
        options
            .tz_str
            .as_deref()
            .expect("explicit factory timezone"),
        &paths,
    )?;
    let dates = crate::host_timezone_bridge::datetime_snapshots_with_paths(&date_values, &paths)?;
    let inputs = dates
        .into_iter()
        .map(|date| (date.wall, date.utc))
        .collect::<Vec<_>>();
    let dates = ephemeris::resolve_sample_inputs_with_dst(
        &inputs,
        std::sync::Arc::new(zone),
        options.lng.expect("explicit observer"),
        settings.is_dst,
        &|message| wall_time_information(py, message),
    )
    .map_err(|error| core_error(py, error))?;
    let captured = CapturedEphe::capture(py)?;
    let template = options.location_data();
    let include_stars = settings.include_stars();
    // Below the polar circles, with a wide margin, every house system is defined.
    const TEMPERATE_LATITUDE_DEG: f64 = 60.0;
    let is_temperate = options
        .lat
        .is_some_and(|latitude| latitude.abs() < TEMPERATE_LATITUDE_DEG);
    // A model that cannot even be looked up reports it when it is used.
    let mut one_at_a_time = is_temperate
        && captured.is_original()
        && uses_installed_models().unwrap_or(false)
        && !logs_debug_traces(py);
    let requested_stars = options.active_fixed_stars.as_ref().map_or(0, Vec::len);
    let mut waiting = Vec::new();
    let mut samples = Vec::with_capacity(dates.len());
    let mut projection_error = None;
    for instant in dates {
        let subject =
            ephemeris::create_sample_subject_using(&template, &instant, &paths, &mut |civil| {
                let data = options.clone().with_civil(civil).into_core()?;
                crate::subject_typed::calculate_result(py, &captured, &data, &paths)
                    .map_err(callback_error)
            })
            .map_err(|error| core_error(py, error))?;
        let is_first = samples.is_empty() && projection_error.is_none();
        if is_first && has_diagnostic(&subject, requested_stars) {
            one_at_a_time = false;
        }
        if !one_at_a_time {
            waiting.push((instant, subject));
        } else if projection_error.is_none() {
            match project(instant, &subject, include_stars) {
                Ok(sample) => samples.push(sample),
                Err(error) => projection_error = Some(error),
            }
        }
    }
    if let Some(error) = projection_error {
        return Err(error);
    }
    for (instant, subject) in waiting {
        samples.push(project(instant, &subject, include_stars)?);
    }
    PyList::new(py, samples)
}

/// Whether each calculation logs the source of its points.
fn logs_debug_traces(py: Python<'_>) -> bool {
    const DEBUG: i32 = 10;
    crate::diagnostics::python_logger(py, "kerykeion.astrological_subject.factory")
        .and_then(|logger| logger.call_method1("isEnabledFor", (DEBUG,))?.is_truthy())
        .unwrap_or(true)
}

/// Whether the calculation of `subject` logged an omission or a fallback, which
/// the following samples then usually log too.
fn has_diagnostic(subject: &Subject, requested_stars: usize) -> bool {
    !subject.ephemeris_warnings.is_empty()
        || !subject.polar_house_fallbacks.is_empty()
        || subject.fixed_stars.len() < requested_stars
}

fn points<'py, 'point>(
    py: Python<'py>,
    values: impl IntoIterator<Item = &'point ChartPoint>,
) -> PyResult<Bound<'py, PyList>> {
    let models = values
        .into_iter()
        .map(|value| {
            let fields = project(py, value)?.cast_into::<PyDict>()?;
            point_fields(&fields)?;
            validate_fields(py, "KerykeionPointModel", fields.as_any())
        })
        .collect::<PyResult<Vec<_>>>()?;
    PyList::new(py, models)
}
#[pyfunction]
#[pyo3(signature = (*, factory, as_model, result_type=None))]
fn ephemeris_series_data<'py>(
    py: Python<'py>,
    factory: &Bound<'py, PyAny>,
    as_model: bool,
    result_type: Option<Bound<'py, PyType>>,
) -> PyResult<Bound<'py, PyList>> {
    let result_type = output_model(as_model, result_type)?;
    let uses_installed_models = || -> PyResult<bool> {
        for name in [
            "KerykeionPointModel",
            "EphemerisWarningModel",
            "PolarHouseFallbackModel",
        ] {
            if !is_installed_output(py, name)? {
                return Ok(false);
            }
        }
        match &result_type {
            Some(model) => is_installed_model(model.as_any()),
            None => Ok(true),
        }
    };
    project_samples(
        factory,
        uses_installed_models,
        |instant, subject, include_stars| {
            sample_output(
                py,
                instant.date,
                subject,
                include_stars,
                result_type.as_ref(),
            )
        },
    )
}

fn sample_output<'py>(
    py: Python<'py>,
    date: String,
    subject: &Subject,
    include_stars: bool,
    result_type: Option<&Bound<'py, PyType>>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    fields.set_item("date", date)?;
    fields.set_item("planets", points(py, available_points(subject))?)?;
    fields.set_item("houses", points(py, houses_list(subject))?)?;
    fields.set_item(
        "ephemeris_warnings",
        PyList::new(
            py,
            subject
                .ephemeris_warnings
                .iter()
                .map(|value| validate_model(py, "EphemerisWarningModel", value))
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    fields.set_item(
        "polar_house_fallbacks",
        PyList::new(
            py,
            subject
                .polar_house_fallbacks
                .iter()
                .map(|value| validate_model(py, "PolarHouseFallbackModel", value))
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    if include_stars {
        fields.set_item("fixed_stars", points(py, &subject.fixed_stars)?)?;
    }
    match result_type {
        Some(model) => {
            crate::convert::models::validate_registered_model(model.as_any(), fields.as_any())
        }
        None => Ok(fields.into_any()),
    }
}

struct SeriesClock {
    key: String,
    paths: HostTimezonePaths,
    zone: std::sync::Arc<HostTimezone>,
}

impl SeriesClock {
    fn new(py: Python<'_>, key: &str) -> PyResult<Self> {
        let paths = crate::host_timezone_bridge::python_paths(py)?;
        let zone = crate::host_timezone_bridge::resolve_safe_host_zone(py, key, &paths)?;
        Ok(Self {
            key: key.to_owned(),
            paths,
            zone: std::sync::Arc::new(zone),
        })
    }
}

#[pyclass(module = "kerykeion._native")]
struct EphemerisSeriesIterator {
    factory: Option<Py<PyAny>>,
    iterator: Option<Py<PyIterator>>,
    result_type: Option<Py<PyType>>,
    clock: Option<SeriesClock>,
}

impl EphemerisSeriesIterator {
    fn calculate<'py>(
        &mut self,
        py: Python<'py>,
        date: Bound<'py, PyAny>,
        settings: SeriesSettings,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = &settings.birth;
        let timezone = options
            .tz_str
            .as_deref()
            .expect("explicit factory timezone");
        if self
            .clock
            .as_ref()
            .is_none_or(|clock| clock.key != timezone)
        {
            self.clock = Some(SeriesClock::new(py, timezone)?);
        }
        let clock = self
            .clock
            .as_ref()
            .expect("the series clock was just initialized");
        let [snapshot]: [_; 1] =
            crate::host_timezone_bridge::datetime_snapshots_with_paths(&[date], &clock.paths)?
                .try_into()
                .unwrap_or_else(|_| unreachable!("one snapshot is returned for one date"));
        let instant = ephemeris::resolve_sample_input_with_dst(
            snapshot.wall,
            snapshot.utc,
            clock.zone.clone(),
            options.lng.expect("explicit observer"),
            settings.is_dst,
            &|message| wall_time_information(py, message),
        )
        .map_err(|error| core_error(py, error))?;
        let captured = CapturedEphe::capture(py)?;
        let template = options.location_data();
        let subject = ephemeris::create_sample_subject_using(
            &template,
            &instant,
            &clock.paths,
            &mut |civil| {
                let birth = options.clone().with_civil(civil).into_core()?;
                crate::subject_typed::calculate_result(py, &captured, &birth, &clock.paths)
                    .map_err(callback_error)
            },
        )
        .map_err(|error| core_error(py, error))?;
        sample_output(
            py,
            instant.date,
            &subject,
            settings.include_stars(),
            self.result_type.as_ref().map(|model| model.bind(py)),
        )
    }
}

#[pymethods]
impl EphemerisSeriesIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__<'py>(&mut self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        let next = (|| {
            let Some(factory) = self.factory.as_ref().map(|value| value.bind(py)) else {
                return Ok(None);
            };
            if self.iterator.is_none() {
                self.iterator = Some(factory.getattr("dates_list")?.try_iter()?.unbind());
            }
            let date = self
                .iterator
                .as_ref()
                .and_then(|dates| dates.bind(py).clone().next());
            let Some(date) = date else {
                return Ok(None);
            };
            let date = date?;
            let settings = SeriesSettings::read(factory)?;
            self.calculate(py, date, settings).map(Some)
        })();
        match next {
            Ok(Some(sample)) => Ok(Some(sample)),
            finished => {
                self.close();
                finished
            }
        }
    }

    fn close(&mut self) {
        self.factory = None;
        self.iterator = None;
        self.result_type = None;
        self.clock = None;
    }

    fn __traverse__(&self, visit: pyo3::gc::PyVisit<'_>) -> Result<(), pyo3::gc::PyTraverseError> {
        visit.call(&self.factory)?;
        visit.call(&self.iterator)?;
        visit.call(&self.result_type)
    }

    fn __clear__(&mut self) {
        self.close();
    }
}

#[pyfunction]
#[pyo3(signature = (*, factory, as_model, result_type=None))]
fn ephemeris_series_iter<'py>(
    factory: Py<PyAny>,
    as_model: bool,
    result_type: Option<Bound<'py, PyType>>,
) -> PyResult<EphemerisSeriesIterator> {
    Ok(EphemerisSeriesIterator {
        factory: Some(factory),
        iterator: None,
        result_type: output_model(as_model, result_type)?.map(Bound::unbind),
        clock: None,
    })
}
#[pyfunction]
#[pyo3(signature = (*, factory))]
fn ephemeris_series_subjects<'py>(
    py: Python<'py>,
    factory: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    project_samples(
        factory,
        || is_installed_output(py, "AstrologicalSubjectModel"),
        |_, subject, _| subject_model(py, subject, false),
    )
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephemeris_series_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(ephemeris_series_data, module)?)?;
    module.add_function(wrap_pyfunction!(ephemeris_series_iter, module)?)?;
    module.add_function(wrap_pyfunction!(ephemeris_series_subjects, module)?)?;
    Ok(())
}
