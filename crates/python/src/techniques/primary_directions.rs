//! Typed public direction arguments and one captured equatorial provider.
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model};
use kerykeion_core::{
    KerykeionError, Result,
    backend::*,
    configuration::settings::BodyId,
    foundation::{enums::ZodiacType, models::BaseSubject, systems::Perspective},
    techniques::primary_directions::*,
};
use pyo3::{
    prelude::*,
    types::{PyBytes, PyDict, PyString, PyType},
};
use std::cell::Cell;

/// Recover Core's coordinate-specific error when a non-finite field prevents
/// deserialization. Successful reads use the original single-pass model path.
fn direction_subject(value: &Bound<'_, PyAny>) -> PyResult<BaseSubject> {
    extract_model(value).map_err(|error| {
        let py = value.py();
        if !error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
            return error;
        }
        // Never replace an unrelated shape error with a failed diagnostic read.
        let read = |key: &str| value.getattr(key)?.extract::<Option<f64>>();
        let (Ok(day), Ok(lat), Ok(lng)) = (read("julian_day"), read("lat"), read("lng")) else {
            return error;
        };
        match checked_geometry(day, lat, lng) {
            Ok(_) => error,
            Err(cause) => core_error(py, cause),
        }
    })
}

/// Capture the current Python point, aspect and body tables in encounter order.
fn settings(
    points: Vec<String>,
    angles: &Bound<'_, PyDict>,
    planets: &Bound<'_, PyDict>,
) -> PyResult<PrimaryDirectionSettings> {
    Ok(PrimaryDirectionSettings {
        direction_points: points,
        aspect_angles: angles
            .iter()
            .map(|(name, angle)| Ok((name.extract()?, angle.extract()?)))
            .collect::<PyResult<_>>()?,
        planets: planets
            .iter()
            .map(|(name, body)| Ok((name.extract()?, BodyId(body.extract()?))))
            .collect::<PyResult<_>>()?,
    })
}
/// Keep a missing aspect filter distinct from an explicitly empty selection.
fn selected(
    py: Python<'_>,
    raw: &Bound<'_, PyAny>,
    settings: &PrimaryDirectionSettings,
) -> PyResult<Option<Vec<String>>> {
    if raw.is_none() {
        return Ok(None);
    }
    if raw.is_instance_of::<PyString>() || raw.is_instance_of::<PyBytes>() {
        return Err(core_error(
            py,
            KerykeionError::InvalidConfiguration(
                "aspects must be a list of aspect names, not a string.".into(),
            ),
        ));
    }
    let values = raw
        .try_iter()?
        .map(|item| {
            let item = item?;
            Ok(if item.is_instance_of::<PyString>() {
                PrimaryDirectionAspect::Name(item.extract()?)
            } else {
                PrimaryDirectionAspect::Invalid(item.repr()?.extract()?)
            })
        })
        .collect::<PyResult<Vec<_>>>()?;
    settings
        .resolve_arguments(Some(&values))
        .map(Some)
        .map_err(|error| core_error(py, error))
}
/// Send a skipped aspect to the public factory logger, preserving callback errors.
fn diagnostic(py: Python<'_>, event: PrimaryDirectionDiagnostic<'_>) -> Result<()> {
    crate::diagnostics::python_logger(py, "kerykeion.primary_directions.factory")
        .and_then(|logger| {
            logger.call_method1(
                "debug",
                (
                    "Skipping aspect point lambda=%.4f for significator %s: %s",
                    event.longitude,
                    event.significator,
                    event.error.to_string(),
                ),
            )
        })
        .map(|_| ())
        .map_err(callback_error)
}
/// Adapt one captured ephemeris for the duration of a direction calculation.
struct Backend<'a, 'py> {
    /// Original provider and the callbacks visible at entry.
    captured: &'a CapturedEphe<'py>,
    /// Zodiac and perspective flags for calls through the Python provider.
    flags: i32,
    /// TT minus UT in days for the one instant shared by planetocentric calls.
    delta: Cell<Option<f64>>,
}
impl Backend<'_, '_> {
    /// Reject a missing native session instead of selecting another provider.
    fn native<T>(&self, call: impl FnOnce(&dyn EphemerisBackend) -> Result<T>) -> Result<T> {
        self.captured.with_native(call).unwrap_or_else(|| {
            Err(KerykeionError::UnsupportedCapability {
                operation: "native primary directions".into(),
                reason: "the supplied provider has no native session".into(),
            })
        })
    }
    /// Report the native engine or the callback interface.
    fn engine_id(&self) -> EngineId {
        self.captured
            .with_native(|native| TimeAngleService::engine(native))
            .unwrap_or(EngineId::Swiss)
    }
    /// Select flags for this subject without acquiring any ephemeris data.
    fn from_subject<'a, 'py>(
        captured: &'a CapturedEphe<'py>,
        subject: &BaseSubject,
    ) -> Backend<'a, 'py> {
        let flags = 2
            | 256
            | if subject.zodiac_type == ZodiacType::Sidereal {
                65536
            } else {
                0
            }
            | match subject.perspective_type {
                Perspective::TrueGeocentric => 16,
                Perspective::Heliocentric => 8,
                Perspective::Barycentric => 16384,
                Perspective::Topocentric => 32768,
                _ => 0,
            };
        Backend {
            captured,
            flags,
            delta: Cell::new(None),
        }
    }
}
impl TimeAngleService for Backend<'_, '_> {
    /// Identify the provider used for time and angle calculations.
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    /// Read true obliquity in degrees at the UT Julian Day.
    fn true_obliquity(&self, jd: f64) -> Result<f64> {
        if self.captured.original("calc_ut") {
            return self.native(|native| native.true_obliquity(jd));
        }
        (|| -> PyResult<_> {
            self.captured
                .operation("calc_ut")?
                .call1((jd, -1, self.flags))?
                .get_item(0)?
                .get_item(0)?
                .extract()
        })()
        .map_err(callback_error)
    }
    /// Read the Greenwich sidereal time in hours for the same UT instant.
    fn greenwich_sidereal_time_hours(&self, jd: f64) -> Result<f64> {
        if self.captured.original("sidtime") {
            return self.native(|native| native.apparent_sidereal_time_hours(jd, 0.0, None, None));
        }
        self.captured
            .operation("sidtime")
            .and_then(|operation| operation.call1((jd,)))
            .and_then(|value| value.extract())
            .map_err(callback_error)
    }
}
impl EquatorialService for Backend<'_, '_> {
    /// Identify the provider used for equatorial positions.
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    /// Return right ascension and declination in degrees in the requested frame.
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        let operation = if request.planetocentric_center.is_some() {
            "calc_pctr"
        } else {
            "calc_ut"
        };
        if self.captured.original(operation) {
            return self.native(|native| native.equatorial(request));
        }
        (|| -> PyResult<_> {
            let operation = self.captured.operation(operation)?;
            let flags = (self.flags & !65536) | 2048;
            let output = if let Some(center) = request.planetocentric_center {
                let delta = match self.delta.get() {
                    Some(value) => value,
                    None => {
                        let value = self
                            .captured
                            .operation("deltat")?
                            .call1((request.julian_day,))?
                            .extract()?;
                        self.delta.set(Some(value));
                        value
                    }
                };
                operation.call1((
                    request.julian_day + delta,
                    request.body.raw(),
                    center.raw(),
                    flags,
                ))?
            } else {
                operation.call1((request.julian_day, request.body.raw(), flags))?
            };
            let values = output.get_item(0)?;
            Ok(EquatorialPosition {
                right_ascension: values.get_item(0)?.extract()?,
                declination: values.get_item(1)?.extract()?,
            })
        })()
        .map_err(callback_error)
    }
}
/// Validate each output against the requested public model in result order.
fn project<'py, T: serde::Serialize>(
    py: Python<'py>,
    values: &[T],
    class: &Bound<'py, PyType>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    values
        .iter()
        .map(|value| {
            crate::convert::models::validate_registered_model(
                class.as_any(),
                &pythonize::pythonize(py, value)?,
            )
        })
        .collect()
}
/// Build the coordinate table from the subject and currently selected points.
#[pyfunction]
#[pyo3(signature = (*, subject, points, angles, planets, result_type))]
fn primary_direction_speculum<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    points: Vec<String>,
    angles: &Bound<'py, PyDict>,
    planets: &Bound<'py, PyDict>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let settings = settings(points, angles, planets)?;
    let subject = direction_subject(subject)?;
    let captured = CapturedEphe::capture(py)?;
    let backend = Backend::from_subject(&captured, &subject);
    let values = compute_speculum_with_settings(&backend, (&subject).into(), &settings)
        .map_err(|error| core_error(py, error))?;
    project(py, &values, result_type)
}
/// Capture calculation arguments without reading the subject before the filters.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PrimaryDirectionComputeRequest<'py> {
    /// Public model with the natal instant and observer.
    subject: Bound<'py, PyAny>,
    /// Inclusive limit in symbolic years.
    maximum: f64,
    /// Arc conversion rule, `ptolemy` or `naibod`.
    key: String,
    /// Optional aspect names, validated against the supplied table.
    aspects: Bound<'py, PyAny>,
    /// Direction points in public order.
    points: Vec<String>,
    /// Aspect names and angles in degrees.
    angles: Bound<'py, PyDict>,
    /// Configured body identifiers by point name.
    planets: Bound<'py, PyDict>,
    /// Public direction model for each result.
    result_type: Bound<'py, PyType>,
}

/// Validate the filters before acquiring the subject and its provider.
#[pyfunction]
#[pyo3(signature = (**request))]
fn primary_direction_compute<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let PrimaryDirectionComputeRequest {
        subject: bound_subject,
        maximum,
        key,
        aspects: bound_aspects,
        points,
        angles: bound_angles,
        planets: bound_planets,
        result_type: bound_result_type,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "subject",
            "maximum",
            "key",
            "aspects",
            "points",
            "angles",
            "planets",
            "result_type",
        ],
    )?;
    let subject = &bound_subject;
    let aspects = &bound_aspects;
    let angles = &bound_angles;
    let planets = &bound_planets;
    let result_type = &bound_result_type;
    RateKey::parse(&key).map_err(|error| core_error(py, error))?;
    PrimaryDirectionOptions {
        max_years: maximum,
        ..Default::default()
    }
    .validated_max_years()
    .map_err(|error| core_error(py, error))?;
    let settings = settings(points, angles, planets)?;
    let aspects = selected(py, aspects, &settings)?;
    let subject = direction_subject(subject)?;
    let captured = CapturedEphe::capture(py)?;
    let backend = Backend::from_subject(&captured, &subject);
    let values = compute_with_settings(
        &backend,
        (&subject).into(),
        maximum,
        &key,
        aspects.as_deref(),
        &settings,
        Some(&|event| diagnostic(py, event)),
    )
    .map_err(|error| core_error(py, error))?;
    project(py, &values, result_type)
}
/// Export the two direction entry points on the native module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(primary_direction_speculum, module)?)?;
    module.add_function(wrap_pyfunction!(primary_direction_compute, module)?)?;
    Ok(())
}
