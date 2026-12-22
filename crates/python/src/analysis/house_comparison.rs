//! Public geometry/selection conversion for the typed house-overlay kernels.
use crate::convert::{core_error, extract_model, validate_model};
use kerykeion_core::analysis::aspects::AspectFrame;
use kerykeion_core::analysis::house_comparison::{
    self, HouseComparisonInput, HouseComparisonPointInput, HouseComparisonPointSource,
    HouseComparisonRing, HouseComparisonSelectedPointInput,
};
use kerykeion_core::foundation::points::AstrologicalPoint;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

fn error(py: Python<'_>, error: kerykeion_core::KerykeionError) -> PyErr {
    match error {
        kerykeion_core::KerykeionError::BackendFailure(message) => PyValueError::new_err(message),
        error => core_error(py, error),
    }
}
fn selected(py: Python<'_>, names: &[String]) -> PyResult<Vec<AstrologicalPoint>> {
    names
        .iter()
        .map(|name| AstrologicalPoint::parse(name).map_err(|error| core_error(py, error)))
        .collect()
}

/// Read the five declared frame fields; constructor admission needs no geometry.
fn frame(value: &Bound<'_, PyAny>) -> PyResult<AspectFrame> {
    let fields = PyDict::new(value.py());
    for name in [
        "zodiac_type",
        "perspective_type",
        "sidereal_mode",
        "custom_ayanamsa_t0",
        "custom_ayanamsa_ayan_t0",
    ] {
        fields.set_item(name, value.getattr(name)?)?;
    }
    extract_model(fields.as_any())
}

/// Extract only output labels and geometry with canonical numeric admission.
fn point(value: &Bound<'_, PyAny>) -> PyResult<HouseComparisonPointInput> {
    let fields = PyDict::new(value.py());
    for name in ["name", "abs_pos", "position", "sign"] {
        fields.set_item(name, value.getattr(name)?)?;
    }
    extract_model(fields.as_any())
}

fn points(
    value: &Bound<'_, PyAny>,
    tracked: &[AstrologicalPoint],
    active: &[AstrologicalPoint],
) -> PyResult<Vec<(AstrologicalPoint, HouseComparisonSelectedPointInput)>> {
    house_comparison::input_point_fields(tracked, active)
        .into_iter()
        .filter_map(|name| {
            let value = match value.getattr(name.key().as_str()) {
                Ok(value) if value.is_none() => return None,
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            Some((|| {
                Ok((
                    name,
                    HouseComparisonSelectedPointInput {
                        point: point(&value)?,
                        house: extract_model(&value.getattr("house")?)?,
                    },
                ))
            })())
        })
        .collect()
}

/// Resolve each distinct public field once while retaining duplicate list slots.
fn house_values<'py>(value: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let names: Vec<String> = extract_model(&value.getattr("houses_names_list")?)?;
    let mut captured: Vec<(String, Bound<'py, PyAny>)> = Vec::new();
    kerykeion_core::foundation::utilities::collection_fields(&names)
        .into_iter()
        .map(|name| {
            if let Some((_, point)) = captured.iter().find(|(key, _)| key == &name) {
                return Ok(point.clone());
            }
            let point = value.getattr(name.as_str())?;
            captured.push((name, point.clone()));
            Ok(point)
        })
        .collect()
}
fn houses(value: &Bound<'_, PyAny>) -> PyResult<Vec<HouseComparisonPointInput>> {
    // Repeated slots retain their list positions without repeating field reads.
    let mut captured: Vec<(Bound<'_, PyAny>, HouseComparisonPointInput)> = Vec::new();
    house_values(value)?
        .into_iter()
        .map(|value| {
            if let Some((_, point)) = captured.iter().find(|(owner, _)| owner.is(&value)) {
                return Ok(point.clone());
            }
            let point = point(&value)?;
            captured.push((value, point.clone()));
            Ok(point)
        })
        .collect()
}
fn longitudes(value: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    let mut captured: Vec<(Bound<'_, PyAny>, f64)> = Vec::new();
    house_values(value)?
        .into_iter()
        .map(|value| {
            if let Some((_, degree)) = captured.iter().find(|(owner, _)| owner.is(&value)) {
                return Ok(*degree);
            }
            let degree = extract_model(&value.getattr("abs_pos")?)?;
            captured.push((value, degree));
            Ok(degree)
        })
        .collect()
}
fn subject(
    value: &Bound<'_, PyAny>,
    active: &[AstrologicalPoint],
) -> PyResult<HouseComparisonInput> {
    let active_points: Vec<AstrologicalPoint> = extract_model(&value.getattr("active_points")?)?;
    Ok(HouseComparisonInput {
        name: value.getattr("name")?.extract()?,
        points: points(value, &active_points, active)?,
        active_points,
        houses: houses(value)?,
    })
}

#[pyfunction]
#[pyo3(signature = (*, first, second, active))]
fn house_comparison_initialize<'py>(
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    active: Vec<String>,
) -> PyResult<Bound<'py, PyDict>> {
    let py = first.py();
    crate::relationship_score::require_subject_models(first, second)?;
    kerykeion_core::analysis::aspects::require_same_frame_values(frame(first)?, frame(second)?)
        .map_err(|error| core_error(py, error))?;
    let fields = PyDict::new(py);
    fields.set_item("first_subject", first)?;
    fields.set_item("second_subject", second)?;
    fields.set_item("active_points", PyList::new(py, active)?)?;
    Ok(fields)
}
#[pyfunction]
#[pyo3(signature = (*, first, second, active))]
fn house_comparison_compute<'py>(
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    active: Vec<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = first.py();
    crate::relationship_score::require_subject_models(first, second)?;
    let active = selected(py, &active)?;
    let (first, second) = (subject(first, &active)?, subject(second, &active)?);
    let result = house_comparison::compare_houses_from_inputs(&first, &second, &active)
        .map_err(|failure| error(py, failure))?;
    validate_model(py, "HouseComparisonModel", &result)
}
#[pyfunction]
#[pyo3(signature = (*, first, second, active))]
fn house_comparison_points<'py>(
    py: Python<'py>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    active: Vec<String>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    crate::relationship_score::require_subject_models(first, second)?;
    let active = selected(py, &active)?;
    let tracked: Vec<AstrologicalPoint> = extract_model(&first.getattr("active_points")?)?;
    let points = points(first, &tracked, &active)?;
    let first_name = first.getattr("name")?.extract::<String>()?;
    let second_name = second.getattr("name")?.extract::<String>()?;
    let target_cusps = longitudes(second)?;
    let owner_cusps = longitudes(first)?;
    let result = house_comparison::calculate_points_from_inputs(
        HouseComparisonPointSource {
            name: &first_name,
            active_points: &tracked,
            points: &points,
            house_longitudes: &owner_cusps,
        },
        HouseComparisonRing {
            name: &second_name,
            longitudes: &target_cusps,
        },
        &active,
    )
    .map_err(|failure| error(py, failure))?;
    result
        .iter()
        .map(|point| validate_model(py, "PointInHouseModel", point))
        .collect()
}
#[pyfunction]
#[pyo3(signature = (*, first, second))]
fn house_comparison_cusps<'py>(
    py: Python<'py>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    crate::relationship_score::require_subject_models(first, second)?;
    let first_name = first.getattr("name")?.extract::<String>()?;
    let second_name = second.getattr("name")?.extract::<String>()?;
    let cusps = houses(first)?;
    let target_cusps = longitudes(second)?;
    let result = house_comparison::calculate_cusps_from_inputs(
        &first_name,
        &cusps,
        HouseComparisonRing {
            name: &second_name,
            longitudes: &target_cusps,
        },
    )
    .map_err(|failure| error(py, failure))?;
    result
        .iter()
        .map(|point| validate_model(py, "PointInHouseModel", point))
        .collect()
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(house_comparison_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(house_comparison_compute, module)?)?;
    module.add_function(wrap_pyfunction!(house_comparison_points, module)?)?;
    module.add_function(wrap_pyfunction!(house_comparison_cusps, module)?)?;
    Ok(())
}
