//! Typed cartography input conversion, captured ephemeris and public model construction.
use crate::convert::ephe::{CapturedEphe, CapturedPositions, EphemerisHandle, SUBJECT_OPERATIONS};
use crate::convert::{callback_error, core_error};
use kerykeion_core::backend::EquatorialPosition;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::sky::astro_cartography::{
    self as core, AcgLatitudes, AcgNumber, AcgPlanet, AcgPlanets, AcgPrepared, AcgSettings,
};
use pyo3::exceptions::{
    PyAttributeError, PyIndexError, PyOverflowError, PyTypeError, PyValueError,
};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple, PyType};

/// The Python numeric ABC for real scalars other than built-in integers and floats.
static REAL: PyOnceLock<Py<PyType>> = PyOnceLock::new();

/// Keep a scalar's original spelling for Core's input diagnostics.
fn number(value: &Bound<'_, PyAny>) -> PyResult<AcgNumber> {
    let representation = value.repr()?.extract()?;
    let real = if value.is_instance_of::<PyBool>() {
        false
    } else if value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>() {
        true
    } else {
        let py = value.py();
        let class = REAL.get_or_try_init(py, || -> PyResult<Py<PyType>> {
            Ok(py
                .import("numbers")?
                .getattr("Real")?
                .cast_into::<PyType>()?
                .unbind())
        })?;
        value.is_instance(class.bind(py))?
    };
    let scalar = if real {
        match value.extract::<f64>() {
            Ok(value) => Some(value),
            Err(error)
                if error.is_instance_of::<PyTypeError>(value.py())
                    || error.is_instance_of::<PyValueError>(value.py())
                    || error.is_instance_of::<PyOverflowError>(value.py()) =>
            {
                None
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    Ok(AcgNumber {
        real,
        value: scalar,
        representation,
    })
}

/// Preserve the container shape and endpoint types for latitude validation.
fn latitudes(value: &Bound<'_, PyAny>) -> PyResult<AcgLatitudes> {
    let representation = value.repr()?.extract()?;
    let values = if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
        Some(
            value
                .try_iter()?
                .map(|v| number(&v?))
                .collect::<PyResult<Vec<_>>>()?,
        )
    } else {
        None
    };
    Ok(AcgLatitudes {
        values,
        representation,
    })
}

/// Distinguish defaults, explicit empty selections and malformed names.
fn planets(value: &Bound<'_, PyAny>) -> PyResult<AcgPlanets> {
    if value.is_none() {
        return Ok(AcgPlanets::Default);
    }
    if !value.is_instance_of::<PyList>() && !value.is_instance_of::<PyTuple>() {
        return Ok(AcgPlanets::WrongShape);
    }
    Ok(AcgPlanets::Values(
        value
            .try_iter()?
            .map(|value| {
                let value = value?;
                Ok(AcgPlanet {
                    name: if value.is_instance_of::<PyString>() {
                        Some(value.extract()?)
                    } else {
                        None
                    },
                    representation: value.repr()?.extract()?,
                })
            })
            .collect::<PyResult<_>>()?,
    ))
}

/// An equatorial reading held only until the current chart has been projected.
enum Reading<'py> {
    /// Native positions already supply both angles in degrees.
    Native(EquatorialPosition),
    /// A callback's coordinate sequence remains unread until after session cleanup.
    Callback(Bound<'py, PyAny>),
}

impl Reading<'_> {
    /// Read only right ascension and declination, in the order used by the factory.
    fn coordinates(self) -> PyResult<EquatorialPosition> {
        match self {
            Self::Native(position) => Ok(position),
            Self::Callback(values) => Ok(EquatorialPosition {
                right_ascension: values.get_item(0)?.extract()?,
                declination: values.get_item(1)?.extract()?,
            }),
        }
    }
}

/// Read Greenwich sidereal time in hours at the requested UT Julian day.
fn sidereal_hours(captured: &CapturedEphe<'_>, jd: f64) -> PyResult<f64> {
    if !captured.original("sidtime") {
        return captured.operation("sidtime")?.call1((jd,))?.extract();
    }
    captured
        .with_native(|backend| backend.apparent_sidereal_time_hours(jd, 0.0, None, None))
        .ok_or_else(|| {
            pyo3::exceptions::PyNotImplementedError::new_err(
                "the captured owner has no typed native sidereal-time service",
            )
        })?
        .map_err(|error| core_error(captured.provider.py(), error))
}

/// Fetch the clock and all selected bodies before interpreting callback coordinates.
fn read_session<'py>(
    captured: &CapturedEphe<'py>,
    positions: &CapturedPositions<'_, 'py>,
    flags: i32,
    request: &AcgPrepared,
) -> PyResult<(f64, Vec<Reading<'py>>)> {
    let jd = request.julian_day();
    let hours = sidereal_hours(captured, jd)?;
    let mut readings = Vec::with_capacity(request.targets().len());
    if captured.original("calc_ut") {
        for (_, body) in request.targets() {
            let (values, _) = positions.calc_ut(jd, body.raw())?;
            let &[right_ascension, declination, ..] = &*values else {
                return Err(PyIndexError::new_err("tuple index out of range"));
            };
            readings.push(Reading::Native(EquatorialPosition {
                right_ascension,
                declination,
            }));
        }
    } else {
        let calculate = captured.operation("calc_ut")?;
        for (_, body) in request.targets() {
            // The outer result must have slot zero now. A malformed inner pair
            // must not mask a later provider refusal or a failed session reset.
            let values = calculate.call1((jd, body.raw(), flags))?.get_item(0)?;
            readings.push(Reading::Callback(values));
        }
    }
    Ok((hours, readings))
}

/// Release the provider session before Core constructs the latitude grid or lines.
fn calculate(py: Python<'_>, request: &AcgPrepared) -> PyResult<Vec<core::AcgLine>> {
    let provider = CapturedEphe::capture_provider(py)?;
    let operations = if provider.is_instance_of::<EphemerisHandle>() {
        &["calc_ut", "sidtime", "set_ephe_path"]
    } else {
        SUBJECT_OPERATIONS
    };
    let captured = CapturedEphe::capture_provider_operations(provider, operations)?;
    let provider = &captured.provider;
    let flags = ((provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
        | provider.getattr("FLG_SPEED")?.extract::<i32>()?)
        & !provider.getattr("FLG_SIDEREAL")?.extract::<i32>()?)
        | provider.getattr("FLG_EQUATORIAL")?.extract::<i32>()?;
    let positions = captured.positions(flags, SessionConfiguration::default())?;
    let (hours, readings) = match read_session(&captured, &positions, flags, request) {
        Ok(result) => result,
        Err(error) => return Err(positions.finish_after(error)),
    };
    positions.finish()?;
    let coordinates = readings
        .into_iter()
        .map(|reading| reading.coordinates().map_err(callback_error));
    request
        .project(hours, coordinates)
        .map_err(|error| core_error(py, error))
}

/// Build the public point and line declarations from Core-validated values.
/// Ordinary Pydantic constructors preserve explicit fields and nested models.
fn models<'py>(
    py: Python<'py>,
    lines: Vec<core::AcgLine>,
    point_class: &Bound<'py, PyType>,
    line_class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let result = PyList::empty(py);
    for line in lines {
        let points = PyList::empty(py);
        for point in line.points {
            let fields = PyDict::new(py);
            fields.set_item("longitude", point.longitude)?;
            fields.set_item("latitude", point.latitude)?;
            points.append(point_class.call((), Some(&fields))?)?;
        }
        let fields = PyDict::new(py);
        fields.set_item("planet", line.planet)?;
        fields.set_item("line_type", line.line_type.code())?;
        fields.set_item("points", points)?;
        result.append(line_class.call((), Some(&fields))?)?;
    }
    Ok(result.into_any())
}

/// Inputs and public model constructors supplied by the Python factory.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct AstroCartographyRequest<'py> {
    /// Dated subject providing the active planet fields.
    subject: Bound<'py, PyAny>,
    /// Requested latitude spacing in degrees.
    step: Bound<'py, PyAny>,
    /// Legacy argument, accepted but unused by the exact horizon solver.
    tolerance: Bound<'py, PyAny>,
    /// Inclusive latitude bounds in degrees.
    lat_range: Bound<'py, PyAny>,
    /// Explicit planet names or the default-selection sentinel.
    selected_planets: Bound<'py, PyAny>,
    /// Current planet list from the public factory.
    default_planets: Vec<String>,
    /// Upper bound on the projected number of grid points.
    max_projected_points: i64,
    /// Coordinate constructor for the returned lines.
    point_class: Bound<'py, PyType>,
    /// Line constructor for the returned list.
    line_class: Bound<'py, PyType>,
}

/// Validate the requested grid and active points before opening an ephemeris session.
#[pyfunction]
#[pyo3(signature = (**request))]
fn astro_cartography<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let AstroCartographyRequest {
        subject,
        step,
        tolerance: _tolerance,
        lat_range,
        selected_planets,
        default_planets,
        max_projected_points,
        point_class,
        line_class,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "subject",
            "step",
            "tolerance",
            "lat_range",
            "selected_planets",
            "default_planets",
            "max_projected_points",
            "point_class",
            "line_class",
        ],
    )?;
    let settings = AcgSettings {
        planets: default_planets,
        max_projected_points,
    };
    let options = core::prepare_options(
        &number(&step)?,
        &latitudes(&lat_range)?,
        &planets(&selected_planets)?,
        &settings,
    )
    .map_err(|e| core_error(py, e))?;
    let jd = subject.getattr("julian_day")?;
    let jd = if jd.is_none() {
        None
    } else {
        Some(number(&jd)?)
    };
    let mut present = Vec::new();
    for name in options.requested() {
        match subject.getattr(name.to_lowercase()) {
            Ok(value) if !value.is_none() => present.push(name.clone()),
            Ok(_) => {}
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {}
            Err(error) => return Err(error),
        }
    }
    let prepared =
        core::prepare_subject(options, jd.as_ref(), &present).map_err(|e| core_error(py, e))?;
    if prepared.is_empty() {
        return Ok(PyList::empty(py).into_any());
    }
    models(py, calculate(py, &prepared)?, &point_class, &line_class)
}

/// Register the single Python cartography entry point.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(astro_cartography, module)?)?;
    Ok(())
}
