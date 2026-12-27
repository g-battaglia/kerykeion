//! Typed lunation inputs, captured position services and canonical public models.

use std::cell::{Cell, RefCell};

use crate::convert::ephe::{CapturedEphe, CapturedPositions, published_import_mode};
use crate::convert::{callback_error, core_error};
use crate::sky::geocentric::{MOON, SUN, is_geocentric_longitude};
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{SiderealMode, parse_search_zodiac};
use kerykeion_core::sky::lunations::{
    LunationEphemeris, LunationFinderFactory, LunationRange, LunationsCollection, ZodiacConfig,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::exceptions::{PyAttributeError, PyIndexError, PyRuntimeError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyType};

/// Body identifiers and flags captured once for a nonempty search.
#[derive(Clone, Copy)]
struct Parameters {
    /// Provider's Sun identifier.
    sun: i32,
    /// Provider's Moon identifier.
    moon: i32,
    /// Tropical search flags, without the chart's speed or zodiac flags.
    base_flags: i32,
}

/// Path ownership follows the imported facade, even with replacement callbacks.
#[derive(Clone, Copy)]
enum PhasePath<'a> {
    /// The active `LibEphemeris` session already owns the path for the entire scan.
    Session,
    /// Phase helpers reapply their default, including an explicit `None`.
    Swiss(Option<&'a str>),
}

/// Keep Python callbacks and the active session outside the scalar search kernel.
struct Provider<'a, 'py> {
    /// Operations captured at the public call boundary.
    captured: &'a CapturedEphe<'py>,
    /// One configured scope, temporarily removed during each pair of reads.
    positions: RefCell<Option<CapturedPositions<'a, 'py>>>,
    /// Absent until the range and frame have passed validation.
    parameters: Cell<Option<Parameters>>,
    /// Whether each phase search must reapply a helper path.
    phase_path: PhasePath<'a>,
    /// Provider error class used to distinguish expected search failures.
    error_class: Bound<'py, PyAny>,
}

/// Capture the session once and release it before projecting the collection.
impl<'a, 'py> Provider<'a, 'py> {
    /// Open the chart frame, preserving setup and callback failures.
    fn configure(&self, zodiac: ZodiacType, mode: Option<&str>) -> Result<()> {
        let configured = (|| -> PyResult<()> {
            let value = &self.captured.provider;
            let base_flags = value.getattr("FLG_SWIEPH")?.extract::<i32>()?;
            let mut flags = base_flags | value.getattr("FLG_SPEED")?.extract::<i32>()?;
            if zodiac == ZodiacType::Sidereal {
                flags |= value.getattr("FLG_SIDEREAL")?.extract::<i32>()?;
            }
            let parameters = Parameters {
                sun: value.getattr("SUN")?.extract()?,
                moon: value.getattr("MOON")?.extract()?,
                base_flags,
            };
            let positions = self.captured.positions(
                flags,
                SessionConfiguration {
                    zodiac_type: Some(zodiac.as_str().into()),
                    sidereal_mode: mode.map(str::to_owned),
                    ..Default::default()
                },
            )?;
            self.parameters.set(Some(parameters));
            self.positions.replace(Some(positions));
            Ok(())
        })();
        configured.map_err(callback_error)
    }

    /// Read Sun then Moon longitude in degrees at a UT Julian day.
    fn pair(&self, jd: f64, tropical: bool) -> Result<(f64, f64)> {
        let result = (|| -> PyResult<_> {
            let parameters = self.parameters.get().ok_or_else(|| {
                PyRuntimeError::new_err("lunation positions require a configured session")
            })?;
            // Release the cell before any extension callable can run.
            let positions =
                self.positions.borrow_mut().take().ok_or_else(|| {
                    PyRuntimeError::new_err("lunation positions are already in use")
                })?;
            let values = (|| -> PyResult<_> {
                let (sun, _) = if tropical {
                    positions.calc_ut_with_flags(jd, parameters.sun, parameters.base_flags)?
                } else {
                    positions.calc_ut(jd, parameters.sun)?
                };
                let (moon, _) = if tropical {
                    positions.calc_ut_with_flags(jd, parameters.moon, parameters.base_flags)?
                } else {
                    positions.calc_ut(jd, parameters.moon)?
                };
                let moon = moon
                    .first()
                    .copied()
                    .ok_or_else(|| PyIndexError::new_err("tuple index out of range"))?;
                let sun = sun
                    .first()
                    .copied()
                    .ok_or_else(|| PyIndexError::new_err("tuple index out of range"))?;
                Ok((sun, moon))
            })();
            self.positions.replace(Some(positions));
            values
        })();
        result.map_err(callback_error)
    }

    /// Run cleanup once, or do nothing when the range needed no session.
    fn finish(&self) -> PyResult<()> {
        let positions = self.positions.borrow_mut().take();
        positions
            .map(CapturedPositions::finish)
            .transpose()
            .map(|_| ())
    }
}

/// Supply separate tropical search and configured chart reads to Core.
impl LunationEphemeris for Provider<'_, '_> {
    /// The unchanged native service reports real positions; a replaced one may
    /// not, and neither do other bodies or flags in the public constants.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.captured.original("calc_ut")
            && self.parameters.get().is_some_and(|parameters| {
                [parameters.sun, parameters.moon] == [SUN, MOON]
                    && is_geocentric_longitude(parameters.base_flags)
            });
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }

    /// Return the tropical longitudes used to solve for phase crossings.
    fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
        self.pair(jd, true)
    }

    /// Return the requested zodiac's longitudes for a located event.
    fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
        self.pair(jd, false)
    }

    /// Find a target elongation in degrees from a UT Julian day, logging recoverable failures.
    fn phase_search(&self, jd: f64, target: f64, forward: bool) -> Result<Option<f64>> {
        let py = self.captured.provider.py();
        let prepared = match self.phase_path {
            PhasePath::Session => Ok(()),
            PhasePath::Swiss(path) => self.captured.set_path(path, false).map_err(callback_error),
        };
        let searched = prepared
            .and_then(|()| kerykeion_core::sky::moon_phase::solve_phase(self, jd, target, forward));
        match searched {
            Ok(value) => Ok(value),
            Err(error) => {
                let error = core_error(py, error);
                let expected = error.is_instance_of::<PyRuntimeError>(py)
                    || error.is_instance(py, &self.error_class)
                    || error.is_instance_of::<crate::errors::NativeCalculationError>(py);
                let unexpected = error.is_instance_of::<PyAttributeError>(py)
                    || error.is_instance_of::<PyTypeError>(py)
                    || error.is_instance_of::<PyIndexError>(py);
                if !expected && !unexpected {
                    return Err(callback_error(error));
                }
                let logged = (|| -> PyResult<()> {
                    let logger = crate::diagnostics::python_logger(
                        py,
                        "kerykeion.moon_phase_details.utils",
                    )?;
                    let kwargs = PyDict::new(py);
                    if unexpected {
                        kwargs.set_item("exc_info", true)?;
                    }
                    logger.call_method(
                        if expected { "debug" } else { "error" },
                        (
                            if expected {
                                "Lunar phase calculation failed (expected): %s"
                            } else {
                                "Unexpected error in lunar phase calculation: %s"
                            },
                            error.value(py),
                        ),
                        Some(&kwargs),
                    )?;
                    Ok(())
                })();
                logged.map_err(callback_error)?;
                Ok(None)
            }
        }
    }
}

/// Validate the event point against its canonical Python model.
fn point<'py>(
    py: Python<'py>,
    point: &kerykeion_core::foundation::models::ChartPoint,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = pythonize::pythonize(py, point)?.cast_into::<PyDict>()?;
    crate::convert::subject::point_fields(&fields)?;
    crate::convert::validate_fields(py, "KerykeionPointModel", fields.as_any())
}

/// Preserve chronological order and the original UT Julian-day bounds.
fn collection<'py>(
    py: Python<'py>,
    value: LunationsCollection,
    event_class: &Bound<'py, PyType>,
    collection_class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let events = PyList::empty(py);
    for event in value.lunations {
        let fields = PyDict::new(py);
        fields.set_item("phase", event.phase)?;
        fields.set_item("julian_day", event.julian_day)?;
        fields.set_item("iso_utc", event.iso_utc)?;
        fields.set_item("sun", point(py, &event.sun)?)?;
        fields.set_item("moon", point(py, &event.moon)?)?;
        events.append(crate::convert::models::construct_registered_model(
            event_class.as_any(),
            &fields,
            None,
        )?)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("start_jd", value.start_jd)?;
    fields.set_item("end_jd", value.end_jd)?;
    fields.set_item("lunations", events)?;
    crate::convert::models::construct_registered_model(collection_class.as_any(), &fields, None)
}

/// Validate the range and frame, then scan under one captured session.
/// A cleanup failure retains the search error as its Python context.
fn scan<'py>(
    py: Python<'py>,
    request: LunationsFromJulianDayRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let LunationsFromJulianDayRequest {
        start,
        end,
        phases,
        zodiac,
        mode,
        path,
        event_class,
        collection_class,
    } = request;
    let captured = CapturedEphe::capture(py)?;
    let provider = Provider {
        error_class: captured.provider.getattr("Error")?,
        captured: &captured,
        positions: RefCell::new(None),
        parameters: Cell::new(None),
        phase_path: if published_import_mode(py)?.is_some() {
            PhasePath::Session
        } else {
            PhasePath::Swiss(path.as_deref())
        },
    };
    let phase_names = phases
        .as_ref()
        .map(|phases| phases.iter().map(String::as_str).collect::<Vec<_>>());
    let range = LunationRange::from_julian_days((start, end), phase_names.as_deref())
        .map_err(|error| core_error(py, error))?;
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
    let result = range
        .scan_with_calendar(&provider, zodiac, sidereal, &captured, Some(&configure))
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

/// Complete request after the Python facade has applied its defaults.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct LunationsFromJulianDayRequest<'py> {
    /// Start of the search in UT Julian days.
    start: f64,
    /// End of the search in UT Julian days.
    end: f64,
    /// Requested phase names; `None` selects all and an empty list selects none.
    phases: Option<Vec<String>>,
    /// Chart zodiac name, independent of the tropical phase search.
    zodiac: String,
    /// Optional named sidereal mode for chart positions.
    mode: Option<String>,
    /// Lunar helper default path supplied by the facade.
    path: Option<String>,
    /// Canonical model for one phase crossing.
    event_class: Bound<'py, PyType>,
    /// Canonical model for the entire range.
    collection_class: Bound<'py, PyType>,
}

/// Search a UT Julian-day range using the caller's output model classes.
#[pyfunction]
#[pyo3(signature = (**request))]
fn lunations_from_julian_day<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = crate::convert::request::extract_complete::<LunationsFromJulianDayRequest<'py>>(
        py,
        request,
        &[
            "start",
            "end",
            "phases",
            "zodiac",
            "mode",
            "path",
            "event_class",
            "collection_class",
        ],
    )?;
    scan(py, request)
}

/// Keep ISO strings alive until Core converts both endpoints to UT Julian days.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct LunationsFromIsoRangeRequest<'py> {
    /// Start date or timestamp, including any supplied UTC offset.
    start: pyo3::pybacked::PyBackedStr,
    /// End date or timestamp; date-only input includes the entire day.
    end: pyo3::pybacked::PyBackedStr,
    /// Requested phase names, preserving `None` versus an empty list.
    phases: Option<Vec<String>>,
    /// Zodiac for the resulting chart positions.
    zodiac: String,
    /// Optional named sidereal mode.
    mode: Option<String>,
    /// Lunar helper default path supplied by the facade.
    path: Option<String>,
    /// Canonical event model.
    event_class: Bound<'py, PyType>,
    /// Canonical collection model.
    collection_class: Bound<'py, PyType>,
}

/// Parse ISO bounds before acquiring the session used by the Julian-day scan.
#[pyfunction]
#[pyo3(signature = (**request))]
fn lunations_from_iso_range<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let LunationsFromIsoRangeRequest {
        start: bound_start,
        end: bound_end,
        phases,
        zodiac,
        mode,
        path,
        event_class,
        collection_class,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "start",
            "end",
            "phases",
            "zodiac",
            "mode",
            "path",
            "event_class",
            "collection_class",
        ],
    )?;
    let start = bound_start.as_str();
    let end = bound_end.as_str();
    let (start, end) = LunationFinderFactory::iso_range_bounds(start, end)
        .map_err(|error| core_error(py, error))?;
    scan(
        py,
        LunationsFromJulianDayRequest {
            start,
            end,
            phases,
            zodiac,
            mode,
            path,
            event_class,
            collection_class,
        },
    )
}

/// Register both native lunation entry points on the extension module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(lunations_from_julian_day, module)?)?;
    module.add_function(wrap_pyfunction!(lunations_from_iso_range, module)?)?;
    Ok(())
}
