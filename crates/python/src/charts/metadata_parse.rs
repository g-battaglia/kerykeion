//! Typed public SVG metadata records and physical-state formatting.

use kerykeion_core::rendering::charts::{
    PointPhysicalState, StateNumber, parse_chart_points, parse_indicators,
    physical_state_attributes,
};
use pyo3::exceptions::{PyAttributeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyInt, PyTuple, PyType};
use serde::Serialize;

fn metadata_error(py: Python<'_>, error: kerykeion_core::KerykeionError) -> PyErr {
    match error {
        kerykeion_core::KerykeionError::InvalidConfiguration(message) => {
            PyValueError::new_err(message)
        }
        error => crate::convert::core_error(py, error),
    }
}

fn field<'py>(point: &Bound<'py, PyAny>, name: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    match point.getattr(name) {
        Ok(value) => Ok((!value.is_none()).then_some(value)),
        Err(error) if error.is_instance_of::<PyAttributeError>(point.py()) => Ok(None),
        Err(error) => Err(error),
    }
}

fn state_number(point: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<StateNumber>> {
    field(point, name)?
        .map(|value| {
            if value.is_instance_of::<PyInt>() {
                value.extract().map(StateNumber::Integer)
            } else {
                value.extract().map(StateNumber::Float)
            }
        })
        .transpose()
}

fn state_text(point: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<String>> {
    field(point, name)?
        .map(|value| value.str()?.extract())
        .transpose()
}

#[pyfunction]
#[pyo3(signature = (*, point))]
fn svg_point_state(point: &Bound<'_, PyAny>) -> PyResult<String> {
    let motion_state = state_text(point, "motion_state")?;
    let speed = state_number(point, "speed")?;
    let declination = state_number(point, "declination")?;
    let out_of_bounds = field(point, "is_out_of_bounds")?
        .map(|value| {
            if value.is_instance_of::<PyInt>() {
                value.extract::<i64>().map(|value| value != 0)
            } else {
                value.extract::<bool>()
            }
        })
        .transpose()?
        .unwrap_or(false);
    let magnitude = state_number(point, "magnitude")?;
    let near_point = state_text(point, "near_point")?;
    let orb = state_number(point, "orb")?;
    Ok(physical_state_attributes(&PointPhysicalState {
        motion_state: motion_state.as_deref(),
        speed,
        declination,
        out_of_bounds,
        magnitude,
        near_point: near_point.as_deref(),
        orb,
    }))
}

/// Project typed SVG metadata through the declared dataclass initializer.
fn records<'py, T: Serialize>(
    py: Python<'py>,
    name: &str,
    values: &[T],
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let class = py
        .import("kerykeion.charts.svg_metadata")?
        .getattr(name)?
        .cast_into::<PyType>()?;
    values
        .iter()
        .map(|value| {
            let fields = pythonize::pythonize(py, value)?.cast_into::<PyDict>()?;
            if let Some(angularities) = fields.get_item("angularities")? {
                fields.set_item(
                    "angularities",
                    PyTuple::new(py, angularities.try_iter()?.collect::<PyResult<Vec<_>>>()?)?,
                )?;
            }
            class.call((), Some(&fields))
        })
        .collect()
}

#[pyfunction]
#[pyo3(signature = (*, svg))]
fn svg_metadata_points(py: Python<'_>, svg: &str) -> PyResult<Vec<Py<PyAny>>> {
    let values = py
        .detach(|| parse_chart_points(svg))
        .map_err(|error| metadata_error(py, error))?;
    records(py, "ChartPointTag", &values)
        .map(|records| records.into_iter().map(Bound::unbind).collect())
}

#[pyfunction]
#[pyo3(signature = (*, svg))]
fn svg_metadata_indicators(py: Python<'_>, svg: &str) -> PyResult<Vec<Py<PyAny>>> {
    let values = py
        .detach(|| parse_indicators(svg))
        .map_err(|error| metadata_error(py, error))?;
    records(py, "IndicatorTag", &values)
        .map(|records| records.into_iter().map(Bound::unbind).collect())
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(svg_point_state, module)?)?;
    module.add_function(wrap_pyfunction!(svg_metadata_points, module)?)?;
    module.add_function(wrap_pyfunction!(svg_metadata_indicators, module)?)
}
