//! Typed public planetary phenomena inputs and canonical result projection.
use crate::convert::{core_error, validate_fields};
use kerykeion_core::sky::phenomena::{self, PhenomenaPlan, SolarPhaseThresholds};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
pub(crate) mod backend;

fn thresholds(value: &Bound<'_, PyAny>) -> PyResult<SolarPhaseThresholds> {
    Ok(SolarPhaseThresholds {
        cazimi_deg: value.getattr("cazimi_deg")?.extract()?,
        combust_deg: value.getattr("combust_deg")?.extract()?,
        under_beams_deg: value.getattr("under_beams_deg")?.extract()?,
    })
}
#[pyfunction]
#[pyo3(signature = (*, elongation, value))]
fn phenomena_classify(elongation: f64, value: &Bound<'_, PyAny>) -> PyResult<&'static str> {
    Ok(phenomena::classify_solar_phase(elongation, &thresholds(value)?).as_str())
}
fn calculate<'py>(
    py: Python<'py>,
    day: f64,
    iso: String,
    planets: Option<Vec<String>>,
    supplied: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    kerykeion_core::techniques::predictive::admit_julian_day(Some(day), "julian_day")
        .map_err(|e| core_error(py, e))?;
    let default;
    let model = match supplied {
        Some(value) if !value.is_none() => value,
        None | Some(_) => {
            default = validate_fields(py, "SolarPhaseThresholdsModel", PyDict::new(py).as_any())?;
            &default
        }
    };
    let names = planets
        .as_ref()
        .map(|values| values.iter().map(String::as_str).collect::<Vec<_>>());
    let plan = PhenomenaPlan::new(day, iso, names.as_deref(), thresholds(model)?)
        .map_err(|e| core_error(py, e))?;
    let captured = crate::convert::ephe::CapturedEphe::capture(py)?;
    let backend = backend::EventBackend::new(&captured, Default::default(), [0, 0])?;
    let rows = plan.rows(&backend, &mut |message| {
        backend::warning(py, "kerykeion.planetary_phenomena.factory", message)
    });
    let rows = backend::complete(py, rows, backend)?;
    let collection = plan.finish(rows).map_err(|e| core_error(py, e))?;
    let fields = PyDict::new(py);
    fields.set_item("iso_datetime", collection.iso_datetime)?;
    fields.set_item("julian_day", collection.julian_day)?;
    fields.set_item(
        "phenomena",
        PyList::new(
            py,
            collection
                .phenomena
                .iter()
                .map(|row| {
                    let fields = pythonize::pythonize(py, row)?;
                    validate_fields(py, "PlanetaryPhenomenaModel", &fields)
                })
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    fields.set_item("solar_phase_thresholds", model)?;
    validate_fields(py, "PlanetaryPhenomenaCollectionModel", fields.as_any())
}
#[pyfunction]
#[pyo3(signature=(*, subject, planets, solar_phase_thresholds))]
fn phenomena_from_subject<'py>(
    subject: &Bound<'py, PyAny>,
    planets: Option<Vec<String>>,
    solar_phase_thresholds: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = subject.py();
    let day = subject.getattr("julian_day")?;
    if day.is_none() {
        return Err(crate::canonical::application_error(
            py,
            "Subject is missing Julian Day — cannot compute planetary phenomena (composite subjects are not supported here).",
            None,
        ));
    }
    let day =
        kerykeion_core::techniques::predictive::admit_julian_day(day.extract().ok(), "julian_day")
            .map_err(|e| core_error(py, e))?;
    calculate(
        py,
        day,
        subject.getattr("iso_formatted_utc_datetime")?.extract()?,
        planets,
        solar_phase_thresholds,
    )
}
#[pyfunction]
#[pyo3(signature=(*, day, planets, solar_phase_thresholds))]
fn phenomena_from_julian_day<'py>(
    day: &Bound<'py, PyAny>,
    planets: Option<Vec<String>>,
    solar_phase_thresholds: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = day.py();
    let day =
        kerykeion_core::techniques::predictive::admit_julian_day(day.extract().ok(), "julian_day")
            .map_err(|e| core_error(py, e))?;
    calculate(py, day, String::new(), planets, solar_phase_thresholds)
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(phenomena_classify, module)?)?;
    module.add_function(wrap_pyfunction!(phenomena_from_subject, module)?)?;
    module.add_function(wrap_pyfunction!(phenomena_from_julian_day, module)?)?;
    Ok(())
}
