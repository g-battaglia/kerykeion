//! Typed public context-manager boundaries used by subject callers.
//!
//! Subject creation itself uses the complete typed birth/ISO/current entries.
//! These helpers convert the public configuration once and reuse the shared
//! ephemeris scope and trace adapters.

use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::configuration::settings::ARABIC_PARTS_ORDERED;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::subject::preparation::planet_reader::ArabicPartOperand;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyInt};
use std::path::PathBuf;

/// Immutable native formula objects; identity survives public aliases without
/// reading code objects, globals, callable names or caller-owned attributes.
static ARABIC_FORMULAS: PyOnceLock<[Py<PyAny>; 6]> = PyOnceLock::new();

fn formula_value<'py>(
    asc: &Bound<'py, PyAny>,
    added: &Bound<'py, PyAny>,
    subtracted: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let operand = |value: &Bound<'py, PyAny>| {
        if value.is_instance_of::<PyInt>() {
            value.extract().map(ArabicPartOperand::Integer)
        } else {
            value.extract().map(ArabicPartOperand::Float)
        }
    };
    let py = asc.py();
    let result = kerykeion_core::subjects::subject::preparation::planet_reader::arabic_part_value(
        operand(asc)?,
        operand(added)?,
        operand(subtracted)?,
    )
    .map_err(|error| crate::convert::core_error(py, error))?;
    match result {
        ArabicPartOperand::Integer(value) => Ok(value.into_pyobject(py)?.into_any()),
        ArabicPartOperand::Float(value) => Ok(value.into_pyobject(py)?.into_any()),
    }
}

#[pyfunction]
fn subject_arabic_fortune_day<'py>(
    asc: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
    moon: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, moon, sun)
}

#[pyfunction]
fn subject_arabic_fortune_night<'py>(
    asc: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
    moon: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, sun, moon)
}

#[pyfunction]
fn subject_arabic_spirit_day<'py>(
    asc: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
    moon: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, sun, moon)
}

#[pyfunction]
fn subject_arabic_spirit_night<'py>(
    asc: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
    moon: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, moon, sun)
}

#[pyfunction]
fn subject_arabic_love<'py>(
    asc: &Bound<'py, PyAny>,
    venus: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, venus, sun)
}

#[pyfunction]
fn subject_arabic_faith<'py>(
    asc: &Bound<'py, PyAny>,
    jupiter: &Bound<'py, PyAny>,
    saturn: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    formula_value(asc, jupiter, saturn)
}

fn builtin_formulas(py: Python<'_>) -> PyResult<&[Py<PyAny>; 6]> {
    ARABIC_FORMULAS.get_or_try_init(py, || {
        Ok([
            wrap_pyfunction!(subject_arabic_fortune_day, py)?
                .into_any()
                .unbind(),
            wrap_pyfunction!(subject_arabic_fortune_night, py)?
                .into_any()
                .unbind(),
            wrap_pyfunction!(subject_arabic_spirit_day, py)?
                .into_any()
                .unbind(),
            wrap_pyfunction!(subject_arabic_spirit_night, py)?
                .into_any()
                .unbind(),
            wrap_pyfunction!(subject_arabic_love, py)?
                .into_any()
                .unbind(),
            wrap_pyfunction!(subject_arabic_faith, py)?
                .into_any()
                .unbind(),
        ])
    })
}

/// Expose a fresh Python copy of the Rust parts table and its public formulas.
#[pyfunction]
fn subject_arabic_parts_config(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let table = PyDict::new(py);
    let formulas = builtin_formulas(py)?;
    for ((part, (first, second, third, _)), (day, night)) in
        ARABIC_PARTS_ORDERED
            .into_iter()
            .zip([(0, Some(1)), (2, Some(3)), (4, None), (5, None)])
    {
        let fields = PyDict::new(py);
        let required = if part == AstrologicalPoint::ParsFortunae {
            [first, third, second]
        } else {
            [first, second, third]
        };
        fields.set_item("required", required.map(AstrologicalPoint::as_str).to_vec())?;
        if let Some(night) = night {
            fields.set_item("day_formula", formulas[day].bind(py))?;
            fields.set_item("night_formula", formulas[night].bind(py))?;
        } else {
            fields.set_item("formula", formulas[day].bind(py))?;
        }
        table.set_item(part.as_str(), fields)?;
    }
    Ok(table)
}

/// Convert a public configuration and open the common request-local session.
/// Longitude/latitude are degrees and altitude is metres. The session owner
/// validates the options before configuring the captured native/custom provider.
#[pyfunction]
#[pyo3(signature = (*, ephe_path, config, lng, lat, alt = None))]
fn subject_ephemeris_context<'py>(
    py: Python<'py>,
    ephe_path: PathBuf,
    config: &Bound<'py, PyAny>,
    lng: f64,
    lat: f64,
    alt: Option<f64>,
) -> PyResult<Bound<'py, PyAny>> {
    let zodiac_type: String = config.getattr("zodiac_type")?.extract()?;
    let sidereal_mode = config.getattr("sidereal_mode")?.extract()?;
    let custom_ayanamsa_t0 = config.getattr("custom_ayanamsa_t0")?.extract()?;
    let custom_ayanamsa_ayan_t0 = config.getattr("custom_ayanamsa_ayan_t0")?.extract()?;
    let perspective_type: String = config.getattr("perspective_type")?.extract()?;
    let options = SessionConfiguration {
        zodiac_type: Some(zodiac_type),
        sidereal_mode,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        topo: (perspective_type == "Topocentric").then_some((lng, lat, alt.unwrap_or(0.0))),
        perspective_type: Some(perspective_type),
    };
    crate::ephe_session::session(py, options, Some(ephe_path))
}

/// Return the common optional public trace scope for the selected backend.
/// An explicitly selected
/// backend may supply the documented start/reset callbacks; their errors retain
/// the shared adapter's handling and original Python exception identity.
#[pyfunction]
#[pyo3(signature = (*, backend_name))]
fn subject_ephemeris_trace<'py>(
    py: Python<'py>,
    backend_name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    crate::ephe_session::trace(py, backend_name == "libephemeris")
}

/// Publish the public subject scopes and immutable native Lot formulas.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(subject_arabic_parts_config, module)?)?;
    module.add_function(wrap_pyfunction!(subject_ephemeris_context, module)?)?;
    module.add_function(wrap_pyfunction!(subject_ephemeris_trace, module)?)?;
    let names = [
        "subject_arabic_fortune_day",
        "subject_arabic_fortune_night",
        "subject_arabic_spirit_day",
        "subject_arabic_spirit_night",
        "subject_arabic_love",
        "subject_arabic_faith",
    ];
    for (name, function) in names.into_iter().zip(builtin_formulas(module.py())?) {
        module.add(name, function.bind(module.py()))?;
    }
    Ok(())
}
