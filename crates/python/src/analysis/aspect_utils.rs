//! Typed aspect utility conversion and canonical point-reference projection.

use crate::convert::ephe::{CapturedEphe, EphemerisHandle, original_native_operation};
use crate::convert::{callback_error, core_error, extract_model};
use kerykeion_core::analysis::aspects::{self, AspectSetting};
use kerykeion_core::foundation::models::{BaseSubject, SubjectRef};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use std::collections::HashMap;

fn with_geometry<T>(
    py: Python<'_>,
    call: impl FnOnce(&dyn Fn(f64, f64) -> kerykeion_core::Result<f64>) -> PyResult<T>,
) -> PyResult<T> {
    let provider = CapturedEphe::capture_provider(py)?;
    let operation = provider.getattr("difdeg2n")?;
    if original_native_operation(&provider, &operation, "difdeg2n") {
        let handle = provider.cast::<EphemerisHandle>()?;
        let engine = crate::ephe_calendar::angle::engine(handle.get());
        return call(&|one, two| {
            crate::session::signed_degree_difference(one, two, engine).map_err(callback_error)
        });
    }
    call(&|one, two| {
        operation
            .call1((one, two))
            .and_then(|value| value.extract())
            .map_err(callback_error)
    })
}
#[pyfunction]
fn aspect_difdeg2n(py: Python<'_>, first: f64, second: f64) -> PyResult<f64> {
    with_geometry(py, |geometry| {
        geometry(first, second).map_err(|error| core_error(py, error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, settings, first, second, extra))]
fn aspect_from_points<'py>(
    settings: &Bound<'py, PyAny>,
    first: f64,
    second: f64,
    extra: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let py = settings.py();
    let settings: Vec<AspectSetting> = extract_model(settings)?;
    let mapping = extra.is_instance(&py.import("collections.abc")?.getattr("Mapping")?)?;
    let (deltas, scalar) = if mapping {
        (extract_model::<HashMap<String, f64>>(extra)?, None)
    } else {
        (HashMap::new(), Some(extra.extract()?))
    };
    with_geometry(py, |geometry| {
        let hit =
            aspects::get_aspect_with_geometry(&settings, first, second, &deltas, scalar, geometry)
                .map_err(|error| core_error(py, error))?;
        let result = PyDict::new(py);
        result.set_item("verdict", hit.verdict)?;
        result.set_item("name", hit.name)?;
        result.set_item("orbit", hit.orbit)?;
        result.set_item("distance", hit.distance)?;
        result.set_item("aspect_degrees", hit.aspect_degrees)?;
        result.set_item("diff", hit.diff)?;
        Ok(result)
    })
}
#[pyfunction]
#[pyo3(signature=(*, first, second, aspect, first_speed, second_speed))]
fn aspect_movement(
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
    aspect: &Bound<'_, PyAny>,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
) -> PyResult<&'static str> {
    let py = first.py();
    let first_value = first.extract()?;
    let second_value = second.extract()?;
    let aspect_value = aspect.extract()?;
    let labels: [String; 3] = [
        first.str()?.extract()?,
        second.str()?.extract()?,
        aspect.str()?.extract()?,
    ];
    with_geometry(py, |geometry| {
        aspects::calculate_aspect_movement_with_geometry_labels(
            first_value,
            second_value,
            aspect_value,
            first_speed,
            second_speed,
            [&labels[0], &labels[1], &labels[2]],
            geometry,
        )
        .map(|movement| movement.as_str())
        .map_err(|error| core_error(py, error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, settings, name))]
fn aspect_planet_id(settings: &Bound<'_, PyAny>, name: &Bound<'_, PyAny>) -> PyResult<i64> {
    let name: String = name.str()?.extract()?;
    let settings = settings
        .try_iter()?
        .map(|item| {
            let item = item?;
            Ok((
                item.get_item("name")?.extract()?,
                item.get_item("id")?.extract()?,
            ))
        })
        .collect::<PyResult<Vec<(String, i64)>>>()?;
    aspects::lookup_aspect_point_id(&settings, &name)
        .map_err(|error| PyValueError::new_err(error.to_string()))
}
#[pyfunction]
#[pyo3(signature=(*, subject, requested, settings))]
fn aspect_active_points<'py>(
    subject: &Bound<'py, PyAny>,
    requested: Option<Vec<String>>,
    settings: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    let py = subject.py();
    let value: BaseSubject = extract_model(subject)?;
    let settings: Vec<kerykeion_core::configuration::chart_settings::CelestialPointSetting> =
        extract_model(settings)?;
    let view = SubjectRef::Base(&value);
    let mut originals = Vec::new();
    for name in kerykeion_core::foundation::points::AstrologicalPoint::ALL_NAMES {
        if let Ok(point_name) = name.parse()
            && let Some(point) = view.point(point_name)
        {
            originals.push((
                point as *const _,
                subject.getattr(name.to_lowercase().as_str())?,
            ));
        }
    }
    for name in kerykeion_core::foundation::enums::HouseName::ORDERED {
        originals.push((
            view.house(name) as *const _,
            subject.getattr(name.as_str().to_lowercase().as_str())?,
        ));
    }
    let stars = subject.getattr("fixed_stars")?;
    if !stars.is_none() {
        for (index, point) in value.fixed_stars.iter().enumerate() {
            originals.push((point as *const _, stars.get_item(index)?));
        }
    }
    let sink = |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    let points = aspects::select_active_aspect_points(
        view,
        requested.as_deref().unwrap_or(&[]),
        &settings,
        Some(&sink),
    )
    .map_err(|error| core_error(py, error))?;
    let result = PyList::empty(py);
    for point in points {
        let original = originals
            .iter()
            .find(|(pointer, _)| std::ptr::eq(*pointer, point))
            .ok_or_else(|| {
                pyo3::exceptions::PyRuntimeError::new_err(
                    "selected point has no canonical input owner",
                )
            })?;
        result.append(&original.1)?;
    }
    Ok(result)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(aspect_difdeg2n, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_from_points, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_movement, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_planet_id, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_active_points, module)?)?;
    Ok(())
}
