//! Typed planetary-hour clocks, public settings and canonical model projection.

use crate::convert::ephe::CapturedEphe;
use crate::convert::{core_error, validate_fields};
use chrono::{Datelike, NaiveDate, Timelike};
use kerykeion_core::sky::planetary_hours::{
    self as core, HourTableBoundary, HourTableInput, PlanetaryHoursSettings,
};
use pyo3::exceptions::{PyIndexError, PyOverflowError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDate, PyDict, PyList};

fn date(value: &Bound<'_, PyAny>) -> PyResult<NaiveDate> {
    let value = value.cast::<PyDate>()?;
    NaiveDate::from_ymd_opt(
        value.getattr("year")?.extract()?,
        value.getattr("month")?.extract()?,
        value.getattr("day")?.extract()?,
    )
    .ok_or_else(|| PyValueError::new_err("date components exceed the native calendar range"))
}
fn table_error(py: Python<'_>, error: kerykeion_core::KerykeionError) -> PyErr {
    match error {
        kerykeion_core::KerykeionError::InvalidConfiguration(message) => {
            PyValueError::new_err(message)
        }
        kerykeion_core::KerykeionError::UnrepresentableInstant(message) => {
            PyOverflowError::new_err(message)
        }
        error => core_error(py, error),
    }
}
#[pyfunction]
#[pyo3(signature = (*, day, rulers))]
fn planetary_hours_weekday(day: &Bound<'_, PyAny>, rulers: Vec<String>) -> PyResult<String> {
    let day = date(day)?;
    let rulers: Vec<&str> = rulers.iter().map(String::as_str).collect();
    core::weekday_ruler_with(day, &rulers)
        .map(str::to_owned)
        .map_err(|_| PyIndexError::new_err("tuple index out of range"))
}
fn boundary<'py>(
    py: Python<'py>,
    value: HourTableBoundary,
    endpoints: &[Bound<'py, PyAny>],
    zones: &[Bound<'py, PyAny>],
) -> PyResult<Bound<'py, PyAny>> {
    if let Some(index) = value.endpoint {
        return endpoints
            .get(index)
            .cloned()
            .ok_or_else(|| PyValueError::new_err("invalid planetary-hour endpoint"));
    }
    let zone = if value.zone == 0 {
        py.None().into_bound(py)
    } else {
        zones
            .get(value.zone - 1)
            .cloned()
            .ok_or_else(|| PyValueError::new_err("invalid planetary-hour timezone"))?
    };
    let wall = value.wall;
    py.import("datetime")?.getattr("datetime")?.call1((
        wall.year(),
        wall.month(),
        wall.day(),
        wall.hour(),
        wall.minute(),
        wall.second(),
        wall.nanosecond() / 1000,
        zone,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, sunrise, sunset, next_sunrise, day_ruler, chaldean, count))]
fn planetary_hours_build<'py>(
    py: Python<'py>,
    sunrise: Bound<'py, PyAny>,
    sunset: Bound<'py, PyAny>,
    next_sunrise: Bound<'py, PyAny>,
    day_ruler: &str,
    chaldean: Vec<String>,
    count: usize,
) -> PyResult<Bound<'py, PyList>> {
    let endpoints = [sunrise, sunset, next_sunrise];
    let inputs = crate::host_timezone_bridge::datetime_snapshots(&endpoints)?;
    let mut zones: Vec<Bound<'py, PyAny>> = Vec::new();
    let mut clocks = Vec::new();
    for input in inputs {
        // Original endpoints retain this fold on their supplied object;
        // arithmetic interior boundaries use the datetime default fold zero.
        let _original_fold = input.fold;
        let zone = match input.zone {
            None => 0,
            Some(value) => match zones.iter().position(|zone| zone.is(&value)) {
                Some(index) => index + 1,
                None => {
                    zones.push(value);
                    zones.len()
                }
            },
        };
        clocks.push(HourTableInput {
            wall: input.wall,
            utc: input.utc.map(|v| v.naive_utc()),
            zone,
        });
    }
    let chaldean: Vec<&str> = chaldean.iter().map(String::as_str).collect();
    let settings = PlanetaryHoursSettings {
        chaldean_order: &chaldean,
        weekday_rulers: &core::WEEKDAY_RULER,
        hours_per_half: count,
    };
    let rows = core::build_hour_table(clocks[0], clocks[1], clocks[2], day_ruler, &settings)
        .map_err(|e| table_error(py, e))?;
    let hours = PyList::empty(py);
    let mut start = rows
        .first()
        .map(|row| boundary(py, row.start, &endpoints, &zones))
        .transpose()?;
    for row in rows {
        let end = boundary(py, row.end, &endpoints, &zones)?;
        let fields = PyDict::new(py);
        fields.set_item("index", row.index)?;
        fields.set_item("ruler", row.ruler)?;
        fields.set_item("is_diurnal", row.is_diurnal)?;
        fields.set_item(
            "start",
            start
                .take()
                .ok_or_else(|| PyValueError::new_err("missing planetary-hour start"))?,
        )?;
        fields.set_item("end", &end)?;
        start = Some(end);
        hours.append(validate_fields(py, "PlanetaryHourModel", fields.as_any())?)?;
    }
    Ok(hours)
}
fn moment<'py>(
    py: Python<'py>,
    value: kerykeion_core::foundation::time::ModelDateTime,
) -> PyResult<Bound<'py, PyAny>> {
    crate::sun_times_typed::instant(py, Some(value.isoformat().map_err(|e| core_error(py, e))?))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PlanetaryHoursFromDatetimeRequest {
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    lat: f64,
    lng: f64,
    key: pyo3::pybacked::PyBackedStr,
    chaldean: Vec<String>,
    weekdays: Vec<String>,
    count: usize,
    path: Option<String>,
    pressure: f64,
    temperature: f64,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn planetary_hours_from_datetime<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let PlanetaryHoursFromDatetimeRequest {
        year,
        month,
        day,
        hour,
        minute,
        lat,
        lng,
        key: bound_key,
        chaldean,
        weekdays,
        count,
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
            "hour",
            "minute",
            "lat",
            "lng",
            "key",
            "chaldean",
            "weekdays",
            "count",
            "path",
            "pressure",
            "temperature",
        ],
        &[
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "lat",
            "lng",
            "key",
            "chaldean",
            "weekdays",
            "count",
            "path",
            "pressure",
            "temperature",
        ],
    )?;
    let key = bound_key.as_str();
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = crate::sun_times_typed::SolarBackend::new(&captured, pressure, temperature)?;
    let chaldean: Vec<&str> = chaldean.iter().map(String::as_str).collect();
    let weekdays: Vec<&str> = weekdays.iter().map(String::as_str).collect();
    let settings = PlanetaryHoursSettings {
        chaldean_order: &chaldean,
        weekday_rulers: &weekdays,
        hours_per_half: count,
    };
    let value = core::PlanetaryHoursFactory::from_datetime_with_services(
        core::PlanetaryHoursInput {
            site: kerykeion_core::sky::sun_times::SunTimesInput {
                date: [year, month, day],
                latitude: lat,
                longitude: lng,
                timezone: key,
            },
            hour,
            minute,
        },
        &backend,
        &kerykeion_core::sky::sun_times::SunTimesServices { paths: &paths },
        &settings,
    )
    .map_err(|e| core_error(py, e))?;
    let hours = PyList::empty(py);
    let mut bounds = Vec::new();
    bounds.push(moment(py, value.sunrise)?);
    for row in &value.hours {
        bounds.push(moment(py, row.end)?);
    }
    for (index, row) in value.hours.iter().enumerate() {
        let fields = PyDict::new(py);
        fields.set_item("index", row.index)?;
        fields.set_item("ruler", &row.ruler)?;
        fields.set_item("is_diurnal", row.is_diurnal)?;
        fields.set_item("start", &bounds[index])?;
        fields.set_item("end", &bounds[index + 1])?;
        hours.append(validate_fields(py, "PlanetaryHourModel", fields.as_any())?)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("date", value.date)?;
    fields.set_item("timezone", value.timezone)?;
    fields.set_item("latitude", value.latitude)?;
    fields.set_item("longitude", value.longitude)?;
    fields.set_item("day_ruler", value.day_ruler)?;
    fields.set_item("current_index", value.current_index)?;
    fields.set_item("current_ruler", value.current_ruler)?;
    fields.set_item("sunrise", &bounds[0])?;
    fields.set_item("sunset", &bounds[count])?;
    fields.set_item("next_sunrise", &bounds[count * 2])?;
    fields.set_item("hours", hours)?;
    validate_fields(py, "PlanetaryHoursModel", fields.as_any())
}
/// Register the three public typed planetary-hour delegates.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(planetary_hours_weekday, module)?)?;
    module.add_function(wrap_pyfunction!(planetary_hours_build, module)?)?;
    module.add_function(wrap_pyfunction!(planetary_hours_from_datetime, module)?)?;
    Ok(())
}
