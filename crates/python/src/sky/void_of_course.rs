//! Typed void-of-course requests, captured ephemeris services and public projection.

use crate::convert::ephe::{CapturedEphe, CapturedPositions};
use crate::convert::{callback_error, core_error};
use crate::sky::geocentric::{MOON, is_geocentric_motion};
use chrono::{DateTime, Datelike, Timelike, Utc};
use kerykeion_core::Result;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{SiderealMode, parse_search_zodiac};
use kerykeion_core::sky::void_of_course::{
    self as core, LongitudeProvider, RawAspect, RawMoment, RawVoidWindow, VocAspect, VocBody,
    VocPlanet, VoidOfCourseLocalMoment, VoidOfCourseMoonFactory, VoidOfCourseSettings,
};
use pyo3::{
    exceptions::{PyIndexError, PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyList, PyType},
};
use std::cell::RefCell;

struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: RefCell<Option<CapturedPositions<'a, 'py>>>,
    flags: i32,
    moon: i32,
    native_positions: bool,
    native_difference: bool,
    backend_error: Option<Bound<'py, PyAny>>,
}
impl<'a, 'py> Provider<'a, 'py> {
    fn new(captured: &'a CapturedEphe<'py>, flags: i32) -> PyResult<Self> {
        let backend_error = match captured.provider.getattr("Error") {
            Ok(value) => {
                if let Ok(class) = value.cast::<PyType>() {
                    if class.is_subclass_of::<pyo3::exceptions::PyBaseException>()? {
                        Some(value)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Err(error)
                if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(
                    captured.provider.py(),
                ) =>
            {
                None
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            captured,
            positions: RefCell::new(None),
            flags,
            moon: captured.provider.getattr("MOON")?.extract()?,
            native_positions: captured.original("calc_ut"),
            native_difference: captured.original("difdeg2n"),
            backend_error,
        })
    }
    fn configure(&self, zodiac: ZodiacType, mode: Option<&str>) -> PyResult<()> {
        let positions = self.captured.positions(
            self.flags,
            SessionConfiguration {
                zodiac_type: Some(zodiac.as_str().into()),
                sidereal_mode: mode.map(str::to_owned),
                ..Default::default()
            },
        )?;
        self.positions.replace(Some(positions));
        Ok(())
    }
    fn finish(&self) -> PyResult<()> {
        let positions = self.positions.borrow_mut().take();
        positions
            .map(CapturedPositions::finish)
            .transpose()
            .map(|_| ())
    }
}
impl LongitudeProvider for Provider<'_, '_> {
    /// The public scan accepts any flags, so other frames keep every read.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.native_positions
            && self.native_difference
            && self.moon == MOON
            && is_geocentric_motion(self.flags);
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }

    fn lon_speed(&self, jd: f64, body: VocBody) -> Result<(f64, f64)> {
        let read = (|| -> PyResult<_> {
            let body = if body == VocBody::Moon {
                self.moon
            } else {
                body.body_id().0
            };
            let (values, _) = if self.native_positions {
                // The unchanged compiled entry cannot call a caller's provider.
                // Retain its prepared sessions in place for the complete scan.
                let mut positions = self.positions.borrow_mut();
                if positions.is_none() {
                    *positions = Some(self.captured.current_positions(self.flags)?);
                }
                positions
                    .as_ref()
                    .expect("prepared native position scope")
                    .calc_ut_observed(jd, body)?
            } else {
                // Release interior borrows before a documented caller callback.
                let positions = self.positions.borrow_mut().take();
                let positions = match positions {
                    Some(positions) => positions,
                    None => self.captured.current_positions(self.flags)?,
                };
                let values = positions.calc_ut(jd, body);
                self.positions.replace(Some(positions));
                values?
            };
            let longitude = values
                .first()
                .copied()
                .ok_or_else(|| PyIndexError::new_err("tuple index out of range"))?;
            let speed = values
                .get(3)
                .copied()
                .ok_or_else(|| PyIndexError::new_err("tuple index out of range"))?;
            Ok((longitude, speed))
        })();
        read.map_err(callback_error)
    }
    fn difference(&self, a: f64, b: f64) -> Result<f64> {
        if self.native_difference {
            return Ok(kerykeion_core::analysis::aspects::difdeg2n(a, b));
        }
        self.captured
            .operation("difdeg2n")
            .and_then(|call| call.call1((a, b)))
            .and_then(|value| value.extract())
            .map_err(callback_error)
    }
}

fn settings(bodies: Vec<String>, aspects: Vec<(String, f64)>) -> PyResult<VoidOfCourseSettings> {
    Ok(VoidOfCourseSettings {
        bodies: bodies
            .into_iter()
            .map(|name| {
                VocPlanet::ORDERED
                    .iter()
                    .find(|planet| planet.name() == name)
                    .copied()
                    .ok_or_else(|| {
                        PyValueError::new_err(format!("Unknown void-of-course planet: {name}"))
                    })
            })
            .collect::<PyResult<_>>()?,
        aspects: aspects
            .into_iter()
            .map(|(name, degree)| {
                VocAspect::ORDERED
                    .iter()
                    .find(|aspect| aspect.name() == name)
                    .map(|aspect| (*aspect, degree))
                    .ok_or_else(|| {
                        PyValueError::new_err(format!("Unknown void-of-course aspect: {name}"))
                    })
            })
            .collect::<PyResult<_>>()?,
    })
}
fn jd(value: chrono::NaiveDateTime) -> f64 {
    kerykeion_core::foundation::angles::julian_day_from_utc(
        value.year(),
        value.month() as u8,
        value.day() as u8,
        value.hour() as u8,
        value.minute() as u8,
        value.second() as u8,
        value.nanosecond(),
    )
}
fn flags(captured: &CapturedEphe<'_>, zodiac: ZodiacType) -> PyResult<i32> {
    let ephe = &captured.provider;
    let mut flags = ephe.getattr("FLG_SWIEPH")?.extract::<i32>()?
        | ephe.getattr("FLG_SPEED")?.extract::<i32>()?;
    if zodiac == ZodiacType::Sidereal {
        flags |= ephe.getattr("FLG_SIDEREAL")?.extract::<i32>()?;
    }
    Ok(flags)
}
fn instant(py: Python<'_>, value: DateTime<Utc>) -> PyResult<Bound<'_, PyAny>> {
    crate::sun_times_typed::instant(py, Some(value.to_rfc3339()))
}

fn aspect<'py>(
    py: Python<'py>,
    value: Option<&RawAspect>,
    class: Option<&Bound<'py, PyType>>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(value) = value else {
        return Ok(py.None().into_bound(py));
    };
    let fields = PyDict::new(py);
    fields.set_item("planet", value.planet.name())?;
    fields.set_item("aspect", value.aspect.name())?;
    fields.set_item(
        if class.is_some() {
            "degrees"
        } else {
            "aspect_degrees"
        },
        value.degrees,
    )?;
    fields.set_item("exact_time", instant(py, value.exact_time)?)?;
    match class {
        Some(class) => class.call((), Some(&fields)),
        None => crate::convert::validate_fields(py, "VoidOfCourseAspectModel", fields.as_any()),
    }
}
fn opening<'py>(
    py: Python<'py>,
    event: &Bound<'py, PyAny>,
    value: DateTime<Utc>,
) -> PyResult<Bound<'py, PyAny>> {
    if event.is_none() {
        instant(py, value)
    } else {
        event.getattr("exact_time")
    }
}
fn moment<'py>(
    py: Python<'py>,
    value: RawMoment,
    classes: Option<(&Bound<'py, PyType>, &Bound<'py, PyType>)>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    let event_class = classes.map(|classes| classes.0);
    let last = aspect(py, value.last_aspect.as_ref(), event_class)?;
    let next = aspect(py, value.next_aspect.as_ref(), event_class)?;
    let ingress = instant(py, value.ingress)?;
    fields.set_item("is_void_of_course", value.is_void)?;
    if classes.is_some() {
        fields.set_item("moon_sign_index", value.sign_index)?;
        fields.set_item("next_sign_index", value.next_sign_index)?;
    } else {
        fields.set_item(
            "moon_sign",
            kerykeion_core::foundation::enums::Sign::ORDERED[value.sign_index].code(),
        )?;
        fields.set_item(
            "next_sign",
            kerykeion_core::foundation::enums::Sign::ORDERED[value.next_sign_index].code(),
        )?;
    }
    fields.set_item("ingress", &ingress)?;
    fields.set_item("void_start", opening(py, &last, value.void_start)?)?;
    fields.set_item("void_end", ingress)?;
    fields.set_item("last_aspect", last)?;
    fields.set_item("next_aspect", next)?;
    match classes {
        Some((_, class)) => class.call((), Some(&fields)),
        None => crate::convert::validate_fields(py, "VoidOfCourseMoonModel", fields.as_any()),
    }
}
fn windows<'py>(
    py: Python<'py>,
    values: Vec<RawVoidWindow>,
    classes: Option<(&Bound<'py, PyType>, &Bound<'py, PyType>)>,
) -> PyResult<Bound<'py, PyList>> {
    let output = PyList::empty(py);
    for value in values {
        let fields = PyDict::new(py);
        let event = aspect(
            py,
            value.last_aspect.as_ref(),
            classes.map(|classes| classes.0),
        )?;
        if classes.is_some() {
            fields.set_item("moon_sign_index", value.sign_index)?;
            fields.set_item("next_sign_index", value.next_sign_index)?;
        } else {
            fields.set_item(
                "moon_sign",
                kerykeion_core::foundation::enums::Sign::ORDERED[value.sign_index].code(),
            )?;
            fields.set_item(
                "next_sign",
                kerykeion_core::foundation::enums::Sign::ORDERED[value.next_sign_index].code(),
            )?;
            fields.set_item("duration_minutes", value.duration_minutes)?;
        }
        fields.set_item("void_start", opening(py, &event, value.void_start)?)?;
        fields.set_item("void_end", instant(py, value.void_end)?)?;
        fields.set_item("last_aspect", event)?;
        output.append(match classes {
            Some((_, class)) => class.call((), Some(&fields))?,
            None => {
                crate::convert::validate_fields(py, "VoidOfCourseWindowModel", fields.as_any())?
            }
        })?;
    }
    Ok(output)
}

fn finish<T>(py: Python<'_>, provider: &Provider<'_, '_>, result: PyResult<T>) -> PyResult<T> {
    match (result, provider.finish()) {
        (result, Ok(())) => result,
        (result, Err(cleanup)) => {
            cleanup.set_context(py, result.err());
            Err(cleanup)
        }
    }
}

#[pyfunction]
#[pyo3(signature = (*, value, flags, bodies, aspects, event_class, result_class))]
fn voc_compute_moment<'py>(
    py: Python<'py>,
    value: Bound<'py, PyAny>,
    flags: i32,
    bodies: Vec<String>,
    aspects: Vec<(String, f64)>,
    event_class: Bound<'py, PyType>,
    result_class: Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let settings = settings(bodies, aspects)?;
    let snapshot = crate::host_timezone_bridge::datetime_snapshots(&[value])?
        .into_iter()
        .next()
        .ok_or_else(|| PyValueError::new_err("missing void-of-course datetime"))?;
    let utc = snapshot.utc.ok_or_else(|| {
        PyTypeError::new_err("can't compare offset-naive and offset-aware datetimes")
    })?;
    let captured = CapturedEphe::capture_operations(py, &["calc_ut", "difdeg2n", "set_ephe_path"])?;
    let provider = Provider::new(&captured, flags)?;
    let result = core::compute_void_of_course(&provider, utc, jd(snapshot.wall), &settings)
        .map_err(|error| core_error(py, error));
    moment(
        py,
        finish(py, &provider, result)?,
        Some((&event_class, &result_class)),
    )
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct VocComputeWindowsRequest<'py> {
    start: f64,
    end: f64,
    flags: i32,
    bodies: Vec<String>,
    aspects: Vec<(String, f64)>,
    event_class: Bound<'py, PyType>,
    window_class: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn voc_compute_windows<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyList>> {
    let VocComputeWindowsRequest {
        start,
        end,
        flags,
        bodies,
        aspects,
        event_class,
        window_class,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "start",
            "end",
            "flags",
            "bodies",
            "aspects",
            "event_class",
            "window_class",
        ],
        &[
            "start",
            "end",
            "flags",
            "bodies",
            "aspects",
            "event_class",
            "window_class",
        ],
    )?;
    let settings = settings(bodies, aspects)?;
    let captured = CapturedEphe::capture_operations(py, &["calc_ut", "difdeg2n", "set_ephe_path"])?;
    let provider = Provider::new(&captured, flags)?;
    let result = core::compute_void_windows(&provider, start, end, &settings)
        .map_err(|error| core_error(py, error));
    windows(
        py,
        finish(py, &provider, result)?,
        Some((&event_class, &window_class)),
    )
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct VocFromDatetimeRequest {
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    zone: pyo3::pybacked::PyBackedStr,
    zodiac: pyo3::pybacked::PyBackedStr,
    mode: Option<pyo3::pybacked::PyBackedStr>,
    bodies: Vec<String>,
    aspects: Vec<(String, f64)>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn voc_from_datetime<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let VocFromDatetimeRequest {
        year,
        month,
        day,
        hour,
        minute,
        zone: bound_zone,
        zodiac: bound_zodiac,
        mode: bound_mode,
        bodies,
        aspects,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "year", "month", "day", "hour", "minute", "zone", "zodiac", "mode", "bodies", "aspects",
        ],
        &[
            "year", "month", "day", "hour", "minute", "zone", "zodiac", "mode", "bodies", "aspects",
        ],
    )?;
    let zone = bound_zone.as_str();
    let zodiac = bound_zodiac.as_str();
    let mode = bound_mode.as_deref();
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let utc = VoidOfCourseMoonFactory::local_moment_with_paths(
        VoidOfCourseLocalMoment {
            year,
            month,
            day,
            hour,
            minute,
            zone,
        },
        &paths,
    )
    .map_err(|error| core_error(py, error))?;
    let (zodiac, sidereal) = parse_search_zodiac(zodiac, mode).map_err(|error| {
        core_error(
            py,
            kerykeion_core::KerykeionError::ApplicationError(error.to_string()),
        )
    })?;
    let config = core::validate_zodiac(zodiac, sidereal).map_err(|error| core_error(py, error))?;
    let mode = config.sidereal.map(SiderealMode::as_str).or(mode);
    let settings = settings(bodies, aspects)?;
    let captured = CapturedEphe::capture_operations(py, &["calc_ut", "difdeg2n", "set_ephe_path"])?;
    let provider = Provider::new(&captured, flags(&captured, zodiac)?)?;
    provider.configure(zodiac, mode)?;
    let result = core::compute_void_of_course(&provider, utc, jd(utc.naive_utc()), &settings).map_err(|error| {
        let error = core_error(py, error);
        let expected = provider.backend_error.as_ref().is_some_and(|class| error.is_instance(py, class));
        if expected {
            let detail = match error.value(py).str().and_then(|value| value.extract::<String>()) {
                Ok(detail) => detail, Err(error) => return error,
            };
            crate::canonical::application_error(py, &format!(
            "Void-of-course computation failed at {}: {detail}. This usually means the date falls outside the available ephemeris range; narrow the date range.", core::format_utc_iso(&utc)), Some(error)) }
        else { error }
    });
    moment(py, finish(py, &provider, result)?, None)
}

#[pyfunction]
#[pyo3(signature = (*, start, end, zodiac, mode, bodies, aspects))]
fn voc_from_iso_range<'py>(
    py: Python<'py>,
    start: &str,
    end: &str,
    zodiac: &str,
    mode: Option<&str>,
    bodies: Vec<String>,
    aspects: Vec<(String, f64)>,
) -> PyResult<Bound<'py, PyAny>> {
    let (start_jd, end_jd) = VoidOfCourseMoonFactory::iso_range_bounds(start, end)
        .map_err(|error| core_error(py, error))?;
    let (zodiac, sidereal) = parse_search_zodiac(zodiac, mode).map_err(|error| {
        core_error(
            py,
            kerykeion_core::KerykeionError::ApplicationError(error.to_string()),
        )
    })?;
    let config = core::validate_zodiac(zodiac, sidereal).map_err(|error| core_error(py, error))?;
    let mode = config.sidereal.map(SiderealMode::as_str).or(mode);
    let settings = settings(bodies, aspects)?;
    let captured = CapturedEphe::capture_operations(py, &["calc_ut", "difdeg2n", "set_ephe_path"])?;
    let provider = Provider::new(&captured, flags(&captured, zodiac)?)?;
    VoidOfCourseMoonFactory::configure_window_range(start_jd, end_jd, &|| {
        provider.configure(zodiac, mode).map_err(callback_error)
    })
    .map_err(|error| core_error(py, error))?;
    let result = core::compute_void_windows(&provider, start_jd, end_jd, &settings).map_err(|error| {
        let error = core_error(py, error);
        let expected = error.is_instance_of::<PyValueError>(py) || error.is_instance_of::<PyOverflowError>(py)
            || provider.backend_error.as_ref().is_some_and(|class| error.is_instance(py, class));
        if expected {
            let detail = match error.value(py).str().and_then(|value| value.extract::<String>()) {
                Ok(detail) => detail, Err(error) => return error,
            };
            crate::canonical::application_error(py, &format!(
            "Void-of-course window scan failed for [{}, {}]: {detail}. This usually means the date falls outside the available ephemeris range; narrow the date range.", kerykeion_core::foundation::utilities::python_repr_str(start), kerykeion_core::foundation::utilities::python_repr_str(end)), Some(error)) }
        else { error }
    });
    let values = windows(py, finish(py, &provider, result)?, None)?;
    let fields = PyDict::new(py);
    fields.set_item("start_jd", start_jd)?;
    fields.set_item("end_jd", end_jd)?;
    fields.set_item("windows", values)?;
    crate::convert::validate_fields(py, "VoidOfCourseWindowsCollectionModel", fields.as_any())
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(voc_compute_moment, module)?)?;
    module.add_function(wrap_pyfunction!(voc_compute_windows, module)?)?;
    module.add_function(wrap_pyfunction!(voc_from_datetime, module)?)?;
    module.add_function(wrap_pyfunction!(voc_from_iso_range, module)?)?;
    Ok(())
}
