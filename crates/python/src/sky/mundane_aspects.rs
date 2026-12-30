//! Typed mundane aspect requests and canonical event/model construction.

use std::cell::{Cell, RefCell};

use super::geocentric::is_geocentric_motion;
use crate::convert::ephe::{CapturedEphe, CapturedPositions};
use crate::convert::{callback_error, core_error};
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{SiderealMode, parse_search_zodiac};
use kerykeion_core::sky::mundane_aspects::{
    MundaneAspectEvent, MundaneAspectFactory, MundaneAspectsCollection, MundaneBody,
    MundaneEphemeris, MundaneSearchOptions, ZodiacConfig,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::exceptions::PyIndexError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyType};

struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: RefCell<Option<CapturedPositions<'a, 'py>>>,
    flags: Cell<i32>,
}

fn position_error(jd: f64, error: PyErr) -> KerykeionError {
    let cause = callback_error(error);
    if cause.is_interruption() {
        return cause;
    }
    KerykeionError::ApplicationWithCause {
        message: format!(
            "Mundane aspect search failed at JD {jd:.5}: {cause}. This usually means the date falls outside the available ephemeris range; narrow the date range.",
        ),
        cause: Box::new(cause),
    }
}

impl<'a, 'py> Provider<'a, 'py> {
    fn configure(&self, zodiac: ZodiacType, mode: Option<&str>) -> Result<()> {
        (|| -> PyResult<()> {
            let ephe = &self.captured.provider;
            let mut flags = ephe.getattr("FLG_SWIEPH")?.extract::<i32>()?
                | ephe.getattr("FLG_SPEED")?.extract::<i32>()?;
            if zodiac == ZodiacType::Sidereal {
                flags |= ephe.getattr("FLG_SIDEREAL")?.extract::<i32>()?;
            }
            let positions = self.captured.positions(
                flags,
                SessionConfiguration {
                    zodiac_type: Some(zodiac.as_str().into()),
                    sidereal_mode: mode.map(str::to_owned),
                    ..Default::default()
                },
            )?;
            self.flags.set(flags);
            self.positions.replace(Some(positions));
            Ok(())
        })()
        .map_err(callback_error)
    }

    fn read(&self, jd: f64, body: i32) -> Result<(f64, f64)> {
        if !self.captured.original("calc_ut") {
            // Source wraps only the call and its first tuple access. Scalar
            // admission and coordinate indexes remain outside that handler.
            let values = self
                .captured
                .operation("calc_ut")
                .and_then(|call| call.call1((jd, body, self.flags.get())))
                .and_then(|result| result.get_item(0))
                .map_err(|error| position_error(jd, error))?;
            let longitude = values
                .get_item(0)
                .and_then(|value| value.extract::<f64>())
                .map_err(callback_error)?;
            let speed = values
                .get_item(3)
                .and_then(|value| value.extract::<f64>())
                .map_err(callback_error)?;
            return Ok((longitude.rem_euclid(360.0), speed));
        }
        let positions = self.positions.borrow_mut().take();
        let positions = match positions {
            Some(positions) => positions,
            None => self
                .captured
                .current_positions(self.flags.get())
                .map_err(|error| position_error(jd, error))?,
        };
        let values = positions
            .calc_ut(jd, body)
            .map_err(|error| position_error(jd, error));
        self.positions.replace(Some(positions));
        let (values, _) = values?;
        let longitude = values
            .first()
            .copied()
            .ok_or_else(|| callback_error(PyIndexError::new_err("tuple index out of range")))?;
        let speed = values
            .get(3)
            .copied()
            .ok_or_else(|| callback_error(PyIndexError::new_err("tuple index out of range")))?;
        Ok((longitude.rem_euclid(360.0), speed))
    }

    fn finish(&self) -> PyResult<()> {
        let positions = self.positions.borrow_mut().take();
        positions
            .map(CapturedPositions::finish)
            .transpose()
            .map(|_| ())
    }
}

impl MundaneEphemeris for Provider<'_, '_> {
    /// Only the unchanged native service, read as geocentric ecliptic longitudes.
    /// The public scan accepts any flags, so other frames keep every read.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.captured.original("calc_ut")
            && self.captured.original("difdeg2n")
            && is_geocentric_motion(self.flags.get());
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }
    fn lon_speed(&self, jd: f64, body: MundaneBody) -> Result<(f64, f64)> {
        self.read(jd, body.id.0)
    }
    fn lon_speed_id(&self, jd: f64, body: i32) -> Result<(f64, f64)> {
        self.read(jd, body)
    }
    fn difference(&self, a: f64, b: f64) -> Result<f64> {
        if self.captured.original("difdeg2n") {
            return Ok(kerykeion_core::analysis::aspects::difdeg2n(a, b));
        }
        self.captured
            .operation("difdeg2n")
            .and_then(|call| call.call1((a, b)))
            .and_then(|result| result.extract())
            .map_err(callback_error)
    }
}

fn events<'py>(
    py: Python<'py>,
    values: Vec<MundaneAspectEvent>,
    class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    for event in values {
        let fields = PyDict::new(py);
        fields.set_item("point_a", event.point_a)?;
        fields.set_item("point_b", event.point_b)?;
        fields.set_item("aspect", event.aspect)?;
        fields.set_item("degrees", event.degrees)?;
        fields.set_item("julian_day", event.julian_day)?;
        result.append(class.call((), Some(&fields))?)?;
    }
    Ok(result)
}

fn collection<'py>(
    py: Python<'py>,
    value: MundaneAspectsCollection,
    event_class: &Bound<'py, PyType>,
    collection_class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let events = PyList::empty(py);
    for event in value.aspects {
        let fields = pythonize::pythonize(py, &event)?.cast_into::<PyDict>()?;
        events.append(crate::convert::models::construct_registered_model(
            event_class.as_any(),
            &fields,
            None,
        )?)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("start_jd", value.start_jd)?;
    fields.set_item("end_jd", value.end_jd)?;
    fields.set_item("aspects", events)?;
    crate::convert::models::construct_registered_model(collection_class.as_any(), &fields, None)
}

#[pyfunction]
#[pyo3(signature = (*, start, end, bodies, aspects, flags, event_class))]
fn mundane_scan<'py>(
    py: Python<'py>,
    start: f64,
    end: f64,
    bodies: Vec<(String, i32)>,
    aspects: Vec<(String, f64)>,
    flags: i32,
    event_class: Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyList>> {
    let captured = CapturedEphe::capture(py)?;
    let provider = Provider {
        captured: &captured,
        positions: RefCell::new(None),
        flags: Cell::new(flags),
    };
    let result = kerykeion_core::sky::mundane_aspects::scan_mundane_aspects_raw(
        &provider, start, end, &bodies, &aspects,
    )
    .map_err(|error| core_error(py, error));
    match (result, provider.finish()) {
        (Ok(value), Ok(())) => events(py, value, &event_class),
        (Err(error), Ok(())) => Err(error),
        (result, Err(cleanup)) => {
            cleanup.set_context(py, result.err());
            Err(cleanup)
        }
    }
}

fn scan<'py>(
    py: Python<'py>,
    request: MundaneFromJulianDayRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let MundaneFromJulianDayRequest {
        start,
        end,
        points,
        aspects,
        zodiac,
        mode,
        event_class,
        collection_class,
    } = request;
    let captured = CapturedEphe::capture(py)?;
    let provider = Provider {
        captured: &captured,
        positions: RefCell::new(None),
        flags: Cell::new(0),
    };
    let points = points
        .as_ref()
        .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
    let aspects = aspects
        .as_ref()
        .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
    let (zodiac, sidereal) = parse_search_zodiac(&zodiac, mode.as_deref())
        .map_err(|error| core_error(py, KerykeionError::ApplicationError(error.to_string())))?;
    let configure = |config: ZodiacConfig| {
        provider.configure(
            config.zodiac,
            config
                .sidereal
                .map(SiderealMode::as_str)
                .or(mode.as_deref()),
        )
    };
    let result = MundaneAspectFactory::from_julian_day_with_calendar(
        &provider,
        start,
        end,
        MundaneSearchOptions {
            points: points.as_deref(),
            aspects: aspects.as_deref(),
            zodiac,
            sidereal,
        },
        &captured,
        Some(&configure),
    )
    .map_err(|error| core_error(py, error));
    match (result, provider.finish()) {
        (Ok(value), Ok(())) => collection(py, value, &event_class, &collection_class),
        (Err(error), Ok(())) => Err(error),
        (result, Err(cleanup)) => {
            cleanup.set_context(py, result.err());
            Err(cleanup)
        }
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct MundaneFromJulianDayRequest<'py> {
    start: f64,
    end: f64,
    points: Option<Vec<String>>,
    aspects: Option<Vec<String>>,
    zodiac: String,
    mode: Option<String>,
    event_class: Bound<'py, PyType>,
    collection_class: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn mundane_from_julian_day<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = crate::convert::request::extract::<MundaneFromJulianDayRequest<'py>>(
        py,
        request,
        &[
            "start",
            "end",
            "points",
            "aspects",
            "zodiac",
            "mode",
            "event_class",
            "collection_class",
        ],
        &[
            "start",
            "end",
            "points",
            "aspects",
            "zodiac",
            "mode",
            "event_class",
            "collection_class",
        ],
    )?;
    scan(py, request)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct MundaneFromIsoRangeRequest<'py> {
    start: pyo3::pybacked::PyBackedStr,
    end: pyo3::pybacked::PyBackedStr,
    points: Option<Vec<String>>,
    aspects: Option<Vec<String>>,
    zodiac: String,
    mode: Option<String>,
    event_class: Bound<'py, PyType>,
    collection_class: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn mundane_from_iso_range<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let MundaneFromIsoRangeRequest {
        start: bound_start,
        end: bound_end,
        points,
        aspects,
        zodiac,
        mode,
        event_class,
        collection_class,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "start",
            "end",
            "points",
            "aspects",
            "zodiac",
            "mode",
            "event_class",
            "collection_class",
        ],
        &[
            "start",
            "end",
            "points",
            "aspects",
            "zodiac",
            "mode",
            "event_class",
            "collection_class",
        ],
    )?;
    let start = bound_start.as_str();
    let end = bound_end.as_str();
    let (start, end) = MundaneAspectFactory::iso_range_bounds(start, end)
        .map_err(|error| core_error(py, error))?;
    scan(
        py,
        MundaneFromJulianDayRequest {
            start,
            end,
            points,
            aspects,
            zodiac,
            mode,
            event_class,
            collection_class,
        },
    )
}

/// Share the existing geocentric provider, including callback and session handling.
/// Both date interfaces select the same core condition and result model.
#[pyfunction]
#[pyo3(signature = (source, condition, bounds, zodiac, mode=None))]
fn longitude_events(
    py: Python<'_>,
    source: &str,
    condition: &str,
    bounds: &Bound<'_, PyAny>,
    zodiac: &str,
    mode: Option<&str>,
) -> PyResult<String> {
    use kerykeion_core::sky::longitude_events::Condition;
    use pyo3::exceptions::PyValueError;
    let query: Condition =
        serde_json::from_str(condition).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let (start, end) = if let Ok((a, b)) = bounds.extract::<(String, String)>() {
        MundaneAspectFactory::iso_range_bounds(&a, &b).map_err(|e| core_error(py, e))?
    } else {
        bounds.extract::<(f64, f64)>()?
    };
    let (zodiac, sidereal) =
        parse_search_zodiac(zodiac, mode).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let config = kerykeion_core::sky::mundane_aspects::validate_zodiac(zodiac, sidereal)
        .map_err(|e| core_error(py, e))?;
    let captured = CapturedEphe::capture(py)?;
    let provider = Provider {
        captured: &captured,
        positions: RefCell::new(None),
        flags: Cell::new(0),
    };
    provider
        .configure(config.zodiac, config.sidereal.map(SiderealMode::as_str))
        .map_err(|e| core_error(py, e))?;
    let result = query.from_julian_day(&provider, source, start, end);
    provider.finish()?;
    let events = result.map_err(|e| core_error(py, e))?;
    serde_json::to_string(&events).map_err(|e| PyValueError::new_err(e.to_string()))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(longitude_events, module)?)?;
    module.add_function(wrap_pyfunction!(mundane_scan, module)?)?;
    module.add_function(wrap_pyfunction!(mundane_from_julian_day, module)?)?;
    module.add_function(wrap_pyfunction!(mundane_from_iso_range, module)?)?;
    Ok(())
}
