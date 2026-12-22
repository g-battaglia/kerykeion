//! Typed Horary/Receptions conversion and public terrestrial-frame admission.
use crate::convert::{core_error, validate_model};
use kerykeion_core::analysis::horary::{
    HoraryIndicatorsFactory, HoraryPointInput, HorarySettings, HorarySnapshot,
};
use kerykeion_core::analysis::receptions::MutualReceptionsFactory;
use kerykeion_core::foundation::enums::{HouseName, Sign};
use pyo3::prelude::*;
use std::collections::{HashMap, HashSet};

/// Extract consumed public geometry once, without a complete model/JSON copy.
fn snapshot(
    subject: &Bound<'_, PyAny>,
    fields: &[String],
    receptions_only: bool,
) -> PyResult<HorarySnapshot> {
    let perspective_type =
        crate::canonical::optional_attr(subject, "perspective_type")?.extract()?;
    let mut points = HashMap::with_capacity(fields.len());
    for field in fields {
        if points.contains_key(field) {
            continue;
        }
        let value = crate::canonical::optional_attr(subject, field)?;
        if value.is_none() {
            continue;
        }
        let name = value.getattr("name")?.extract()?;
        let sign_name: String = value.getattr("sign")?.extract()?;
        let sign = Sign::ORDERED
            .into_iter()
            .find(|sign| sign.code() == sign_name)
            .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("invalid zodiac sign"))?;
        let (position, house, retrograde, essential_dignity) = if receptions_only {
            (None, None, None, None)
        } else {
            let position = crate::canonical::optional_attr(&value, "position")?.extract()?;
            let label: Option<String> =
                crate::canonical::optional_attr(&value, "house")?.extract()?;
            let house = label
                .map(|label| {
                    HouseName::ORDERED
                        .into_iter()
                        .find(|house| house.as_str() == label)
                        .ok_or_else(|| {
                            pyo3::exceptions::PyValueError::new_err("invalid house name")
                        })
                })
                .transpose()?;
            let retrograde = crate::canonical::optional_attr(&value, "retrograde")?.extract()?;
            let essential_dignity =
                crate::canonical::optional_attr(&value, "essential_dignity")?.extract()?;
            (position, house, retrograde, essential_dignity)
        };
        points.insert(
            field.clone(),
            HoraryPointInput {
                name,
                sign,
                position,
                house,
                retrograde,
                essential_dignity,
            },
        );
    }
    Ok(HorarySnapshot {
        perspective_type,
        points,
    })
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct HoraryFromSubjectRequest<'py> {
    subject: Bound<'py, PyAny>,
    moon_void: Option<bool>,
    early: f64,
    late: f64,
    fields: Vec<String>,
    house_numbers: HashMap<String, i64>,
    classical_fields: Vec<String>,
    terrestrial: HashSet<String>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn horary_from_subject<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let HoraryFromSubjectRequest {
        subject: bound_subject,
        moon_void,
        early,
        late,
        fields,
        house_numbers,
        classical_fields,
        terrestrial,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "subject",
            "moon_void",
            "early",
            "late",
            "fields",
            "house_numbers",
            "classical_fields",
            "terrestrial",
        ],
        &[
            "subject",
            "moon_void",
            "early",
            "late",
            "fields",
            "house_numbers",
            "classical_fields",
            "terrestrial",
        ],
    )?;
    let subject = &bound_subject;
    let py = subject.py();
    let settings = HorarySettings {
        early_asc_degree: early,
        late_asc_degree: late,
        cusp_fields: fields,
        house_numbers,
        classical_fields,
        terrestrial_perspectives: terrestrial.into_iter().collect(),
    };
    let subject = snapshot(subject, &settings.input_fields(), false)?;
    let result = HoraryIndicatorsFactory::with_settings(&subject, moon_void, &settings)
        .map_err(|error| core_error(py, error))?;
    validate_model(py, "HoraryIndicatorsModel", &result)
}
#[pyfunction]
#[pyo3(signature = (*, subject, fields, terrestrial))]
fn receptions_from_subject<'py>(
    subject: &Bound<'py, PyAny>,
    fields: Vec<String>,
    terrestrial: HashSet<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = subject.py();
    let subject = snapshot(subject, &fields, true)?;
    let result = MutualReceptionsFactory::with_settings(
        &subject,
        &fields,
        &terrestrial.into_iter().collect::<Vec<_>>(),
    )
    .map_err(|error| core_error(py, error))?;
    validate_model(py, "MutualReceptionsModel", &result)
}
#[pyfunction]
#[pyo3(signature = (*, subject, terrestrial))]
fn utility_has_terrestrial_frame(
    subject: &Bound<'_, PyAny>,
    terrestrial: HashSet<String>,
) -> PyResult<bool> {
    let perspective: Option<String> =
        crate::canonical::optional_attr(subject, "perspective_type")?.extract()?;
    Ok(
        kerykeion_core::subjects::chart_data::is_terrestrial_perspective(
            perspective.as_deref(),
            &terrestrial.into_iter().collect::<Vec<_>>(),
        ),
    )
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(utility_has_terrestrial_frame, module)?)?;
    module.add_function(wrap_pyfunction!(horary_from_subject, module)?)?;
    module.add_function(wrap_pyfunction!(receptions_from_subject, module)?)?;
    Ok(())
}
