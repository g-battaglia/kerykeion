//! Typed station searches over one captured position and calendar scope.
use crate::convert::{
    callback_error, core_error,
    ephe::{CapturedEphe, CapturedPositions},
};
use crate::sky::geocentric::is_geocentric_motion;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::stations::{
    self, StationAdmissionError, StationBody, StationEphemeris, StationSearch,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::{prelude::*, types::PyType};
use std::cell::Cell;

struct Search<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: CapturedPositions<'a, 'py>,
    speed_flags: i32,
    recoverable: Cell<bool>,
}
impl<'a, 'py> Search<'a, 'py> {
    fn new(captured: &'a CapturedEphe<'py>, config: &stations::ZodiacConfig) -> PyResult<Self> {
        let provider = &captured.provider;
        let speed_flags = provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
            | provider.getattr("FLG_SPEED")?.extract::<i32>()?;
        let flags = speed_flags
            | if config.zodiac == kerykeion_core::foundation::enums::ZodiacType::Sidereal {
                provider.getattr("FLG_SIDEREAL")?.extract::<i32>()?
            } else {
                0
            };
        let options = SessionConfiguration {
            zodiac_type: Some(config.zodiac.as_str().into()),
            sidereal_mode: config.sidereal.map(|mode| mode.as_str().into()),
            perspective_type: Some("Apparent Geocentric".into()),
            ..Default::default()
        };
        Ok(Self {
            captured,
            positions: captured.positions(flags, options)?,
            speed_flags,
            recoverable: Cell::new(true),
        })
    }
    fn coordinate(&self, jd: f64, body: StationBody, index: usize, speed: bool) -> Result<f64> {
        self.recoverable.set(true);
        let read = || -> PyResult<f64> {
            let (words, _) = if speed {
                self.positions
                    .calc_ut_with_flags(jd, body.id.raw(), self.speed_flags)?
            } else {
                self.positions.calc_ut(jd, body.id.raw())?
            };
            words.get(index).copied().ok_or_else(|| {
                pyo3::exceptions::PyIndexError::new_err(
                    "position coordinate sequence is missing the requested component",
                )
            })
        };
        read().map_err(|error| {
            self.recoverable.set(
                error.is_instance_of::<pyo3::exceptions::PyException>(self.captured.provider.py()),
            );
            callback_error(error)
        })
    }
    fn finish(self) -> PyResult<()> {
        self.positions.finish()
    }
}
impl StationEphemeris for Search<'_, '_> {
    /// The unchanged native service reports real positions; a replaced one may
    /// not, and neither do other flags in the public constants.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.captured.original("calc_ut") && is_geocentric_motion(self.speed_flags);
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }
    fn speed_tropical(&self, jd: f64, body: StationBody) -> Result<f64> {
        self.coordinate(jd, body, 3, true)
    }
    fn longitude_chart(&self, jd: f64, body: StationBody) -> Result<f64> {
        self.coordinate(jd, body, 0, false)
    }
    fn iso_utc(&self, jd: f64) -> Result<String> {
        kerykeion_core::techniques::predictive::jd_to_iso_utc_with_calendar(self.captured, jd)
    }
    fn edge_error_recoverable(&self) -> bool {
        self.recoverable.get()
    }
    fn calculation_failure(&self, jd: f64, error: KerykeionError) -> KerykeionError {
        if self.recoverable.get() {
            stations::callback_failure(jd, error)
        } else {
            error
        }
    }
}
fn admit(
    py: Python<'_>,
    start: f64,
    end: f64,
    planets: Option<&[String]>,
    zodiac: &str,
    mode: Option<&str>,
) -> PyResult<StationSearch> {
    let names = planets.map(|values| values.iter().map(String::as_str).collect::<Vec<_>>());
    let (zodiac, mode) =
        parse_search_zodiac(zodiac, mode).map_err(|error| core_error(py, error))?;
    stations::prepare_search(start, end, names.as_deref(), zodiac, mode).map_err(
        |error| match error {
            StationAdmissionError::Value(error) => {
                pyo3::exceptions::PyValueError::new_err(error.to_string())
            }
            StationAdmissionError::Application(error) => core_error(py, error),
        },
    )
}
fn project<'py, T: serde::Serialize>(
    py: Python<'py>,
    class: &Bound<'py, PyType>,
    value: &T,
) -> PyResult<Bound<'py, PyAny>> {
    crate::convert::models::validate_registered_model(
        class.as_any(),
        &pythonize::pythonize(py, value)?,
    )
}
fn run<'py>(
    py: Python<'py>,
    request: StationSearch,
    class: &Bound<'py, PyType>,
    periods: bool,
) -> PyResult<Bound<'py, PyAny>> {
    if !request.is_active() {
        return if periods {
            project(
                py,
                class,
                &stations::RetrogradePeriodsCollection {
                    start_jd: request.start_jd,
                    end_jd: request.end_jd,
                    periods: Vec::new(),
                },
            )
        } else {
            project(
                py,
                class,
                &stations::StationsCollection {
                    start_jd: request.start_jd,
                    end_jd: request.end_jd,
                    stations: Vec::new(),
                },
            )
        };
    }
    let captured = CapturedEphe::capture(py)?;
    let provider = Search::new(&captured, &request.config)?;
    if periods {
        let result = request
            .periods(&provider)
            .map_err(|error| core_error(py, error));
        provider.finish()?;
        project(py, class, &result?)
    } else {
        let result = request
            .stations(&provider)
            .map_err(|error| core_error(py, error));
        provider.finish()?;
        project(py, class, &result?)
    }
}

#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
fn stations_from_julian_day<'py>(
    py: Python<'py>,
    start: f64,
    end: f64,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        false,
    )
}
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
fn stations_periods_from_julian_day<'py>(
    py: Python<'py>,
    start: f64,
    end: f64,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        true,
    )
}
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
fn stations_from_iso_range<'py>(
    py: Python<'py>,
    start: &str,
    end: &str,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let (start, end) = stations::iso_bounds(start, end).map_err(|error| core_error(py, error))?;
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        false,
    )
}
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
fn stations_periods_from_iso_range<'py>(
    py: Python<'py>,
    start: &str,
    end: &str,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let (start, end) = stations::iso_bounds(start, end).map_err(|error| core_error(py, error))?;
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        true,
    )
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(stations_from_julian_day, module)?)?;
    module.add_function(wrap_pyfunction!(stations_from_iso_range, module)?)?;
    module.add_function(wrap_pyfunction!(stations_periods_from_julian_day, module)?)?;
    module.add_function(wrap_pyfunction!(stations_periods_from_iso_range, module)?)?;
    Ok(())
}
