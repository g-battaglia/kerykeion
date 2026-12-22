//! Canonical model inputs converted once into the shared typed validation rules.
use kerykeion_core::foundation::model_validation::{ModelFields, inputs, validate_model};
use pyo3::{
    exceptions::{PyAttributeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyBool, PyByteArray, PyBytes, PyDict, PyFloat, PyInt, PyString},
};

/// Convert a legacy cusp's numeric input without calling a Python helper.
/// Invalid numeric text has the Source before-validator's soft failure; normal
/// numeric-conversion callbacks preserve errors outside TypeError/ValueError.
fn cusp_degree(value: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    if value.is_none() {
        return Ok(None);
    }
    let text = if let Ok(value) = value.cast::<PyString>() {
        match value.to_str() {
            Ok(value) => {
                return Ok(kerykeion_core::foundation::numbers::number_text::parse_py_float(value));
            }
            Err(error) if error.is_instance_of::<PyValueError>(value.py()) => return Ok(None),
            Err(error) => return Err(error),
        }
    } else if let Ok(value) = value.cast::<PyBytes>() {
        Some(value.as_bytes().to_vec())
    } else if let Ok(value) = value.cast::<PyByteArray>() {
        Some(value.to_vec())
    } else {
        None
    };
    if let Some(text) = text {
        return Ok(if text.is_ascii() {
            std::str::from_utf8(&text)
                .ok()
                .and_then(kerykeion_core::foundation::numbers::number_text::parse_py_float)
        } else {
            None
        });
    }
    match value.extract::<f64>() {
        Ok(value) => Ok(Some(value)),
        Err(error)
            if error.is_instance_of::<PyTypeError>(value.py())
                || error.is_instance_of::<PyValueError>(value.py()) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn lunar_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let Ok(fields) = value.cast::<PyDict>() else {
        return Ok(value.clone());
    };
    if fields.contains("major_phase")? && fields.contains("stage")? {
        return Ok(value.clone());
    }
    let Some(degrees) = fields.get_item("degrees_between_s_m")? else {
        return Ok(value.clone());
    };
    if degrees.is_instance_of::<PyBool>()
        || !(degrees.is_instance_of::<PyInt>() || degrees.is_instance_of::<PyFloat>())
    {
        return Ok(value.clone());
    }
    let defaults = inputs::lunar_defaults(degrees.extract()?);
    let output = fields.copy()?;
    if !output.contains("major_phase")? {
        output.set_item("major_phase", defaults.major_phase)?;
    }
    if !output.contains("stage")? {
        output.set_item("stage", defaults.stage)?;
    }
    Ok(output.into_any())
}

fn coincident_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let Ok(fields) = value.cast::<PyDict>() else {
        return Ok(value.clone());
    };
    if fields
        .get_item("coincident_house_cusps")?
        .is_some_and(|value| !value.is_none())
    {
        return Ok(value.clone());
    }
    let output = fields.copy()?;
    if output.contains("coincident_house_cusps")? {
        output.del_item("coincident_house_cusps")?;
    }
    let mut cusps = Vec::with_capacity(12);
    for name in inputs::house_fields() {
        let Some(house) = fields.get_item(name)? else {
            return Ok(output.into_any());
        };
        let degree = if let Ok(house) = house.cast::<PyDict>() {
            house.get_item("abs_pos")?
        } else {
            match house.getattr("abs_pos") {
                Ok(value) => Some(value),
                Err(error) if error.is_instance_of::<PyAttributeError>(value.py()) => None,
                Err(error) => return Err(error),
            }
        };
        let Some(degree) = degree else {
            return Ok(output.into_any());
        };
        let Some(degree) = cusp_degree(&degree)? else {
            return Ok(output.into_any());
        };
        cusps.push(degree);
    }
    output.set_item(
        "coincident_house_cusps",
        kerykeion_core::foundation::angles::coincident_longitude_groups(&cusps),
    )?;
    Ok(output.into_any())
}

fn invalid_model(error: kerykeion_core::foundation::model_validation::ModelViolation) -> PyErr {
    PyValueError::new_err(error.to_string())
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn model_lunar_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    lunar_input(value)
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn model_coincident_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    coincident_input(value)
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn model_coincident_groups<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let groups: Vec<Vec<i64>> = value.extract()?;
    inputs::validate_groups(&groups).map_err(PyValueError::new_err)?;
    Ok(value.clone())
}

#[pyfunction]
#[pyo3(signature = (*, zodiac_type, sidereal_mode, custom_ayanamsa_t0, custom_ayanamsa_ayan_t0))]
fn model_ayanamsa(
    zodiac_type: &str,
    sidereal_mode: Option<&str>,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
) -> PyResult<()> {
    validate_model(ModelFields::Ayanamsa {
        zodiac_type,
        sidereal_mode,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
    })
    .map_err(invalid_model)
}

#[pyfunction]
#[pyo3(signature = (*, composite_chart_type, house_anchor, house_frame))]
fn model_composite_frame(
    composite_chart_type: &str,
    house_anchor: Option<&str>,
    house_frame: Option<&str>,
) -> PyResult<()> {
    validate_model(ModelFields::CompositeFrame {
        composite_chart_type,
        house_anchor,
        house_frame,
    })
    .map_err(invalid_model)
}

#[pyfunction]
#[pyo3(signature = (*, cazimi_deg, combust_deg, under_beams_deg))]
fn model_solar_thresholds(cazimi_deg: f64, combust_deg: f64, under_beams_deg: f64) -> PyResult<()> {
    validate_model(ModelFields::SolarThresholds {
        cazimi_deg,
        combust_deg,
        under_beams_deg,
    })
    .map_err(invalid_model)
}

#[pyfunction]
#[pyo3(signature = (*, aspect, aspect_degrees))]
fn model_void_aspect(aspect: &Bound<'_, PyAny>, aspect_degrees: f64) -> PyResult<()> {
    validate_model(ModelFields::VoidAspect {
        aspect: pythonize::depythonize(aspect)?,
        aspect_degrees,
    })
    .map_err(invalid_model)
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn model_aware_sun_time<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let present = !value.is_none();
    let aware = !present || !value.getattr("tzinfo")?.is_none();
    validate_model(ModelFields::AwareSunTime { present, aware }).map_err(invalid_model)?;
    Ok(value.clone())
}

/// Register the typed rules used by canonical Pydantic validators.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(model_lunar_input, module)?)?;
    module.add_function(wrap_pyfunction!(model_coincident_input, module)?)?;
    module.add_function(wrap_pyfunction!(model_coincident_groups, module)?)?;
    module.add_function(wrap_pyfunction!(model_ayanamsa, module)?)?;
    module.add_function(wrap_pyfunction!(model_composite_frame, module)?)?;
    module.add_function(wrap_pyfunction!(model_solar_thresholds, module)?)?;
    module.add_function(wrap_pyfunction!(model_void_aspect, module)?)?;
    module.add_function(wrap_pyfunction!(model_aware_sun_time, module)?)?;
    Ok(())
}
