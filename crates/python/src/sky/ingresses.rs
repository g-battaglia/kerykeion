//! Typed public ingress collections over the existing Core scan and fold kernels.
mod backend;

use crate::convert::{core_error, ephe::CapturedEphe};
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::ingresses::{self, IngressAdmissionError, IngressSearch};
use pyo3::prelude::*;
use pyo3::types::PyType;

fn admit(
    py: Python<'_>,
    start: f64,
    end: f64,
    planets: Option<&[String]>,
    zodiac: &str,
    mode: Option<&str>,
) -> PyResult<IngressSearch> {
    let names = planets.map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
    let (zodiac, mode) =
        parse_search_zodiac(zodiac, mode).map_err(|error| core_error(py, error))?;
    ingresses::prepare_search(start, end, names.as_deref(), zodiac, mode).map_err(|error| {
        match error {
            IngressAdmissionError::Value(error) => {
                pyo3::exceptions::PyValueError::new_err(error.to_string())
            }
            IngressAdmissionError::Application(error) => core_error(py, error),
        }
    })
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
    request: IngressSearch,
    class: &Bound<'py, PyType>,
    periods: bool,
) -> PyResult<Bound<'py, PyAny>> {
    if !request.is_active() {
        return if periods {
            project(
                py,
                class,
                &ingresses::SignPeriodsCollection {
                    start_jd: request.start_jd,
                    end_jd: request.end_jd,
                    periods: Vec::new(),
                },
            )
        } else {
            project(
                py,
                class,
                &ingresses::SignIngressesCollection {
                    start_jd: request.start_jd,
                    end_jd: request.end_jd,
                    ingresses: Vec::new(),
                },
            )
        };
    }
    let captured = CapturedEphe::capture(py)?;
    let backend = backend::Search::new(&captured, &request.config)?;
    if periods {
        let result = request
            .periods(&backend)
            .map_err(|error| core_error(py, error));
        backend.finish()?;
        project(py, class, &result?)
    } else {
        let result = request
            .events(&backend)
            .map_err(|error| core_error(py, error));
        backend.finish()?;
        project(py, class, &result?)
    }
}

/// Admit finite UT Julian-day bounds and execute the typed ingress search once.
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
pub(crate) fn sign_ingresses_from_julian_day<'py>(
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
/// Admit finite UT Julian-day bounds and execute the typed sign-period fold once.
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
pub(crate) fn sign_periods_from_julian_day<'py>(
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
/// Parse ISO bounds with the native Gregorian rule before typed admission/search.
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
pub(crate) fn sign_ingresses_from_iso_range<'py>(
    py: Python<'py>,
    start: &str,
    end: &str,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let (start, end) = ingresses::iso_bounds(start, end).map_err(|error| core_error(py, error))?;
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        false,
    )
}
/// Parse ISO bounds and preserve requested body order through the typed period fold.
#[pyfunction]
#[pyo3(signature=(*, start, end, planets, zodiac, mode, result_type))]
pub(crate) fn sign_periods_from_iso_range<'py>(
    py: Python<'py>,
    start: &str,
    end: &str,
    planets: Option<Vec<String>>,
    zodiac: &str,
    mode: Option<&str>,
    result_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let (start, end) = ingresses::iso_bounds(start, end).map_err(|error| core_error(py, error))?;
    run(
        py,
        admit(py, start, end, planets.as_deref(), zodiac, mode)?,
        result_type,
        true,
    )
}
