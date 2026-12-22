//! Typed public wheel-placement and text-metric boundaries.

use kerykeion_core::rendering::{charts, info_rows, side_grids};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFloat};

#[pyfunction]
#[pyo3(signature = (*, values))]
fn chart_isotonic(py: Python<'_>, values: Vec<f64>) -> PyResult<Vec<f64>> {
    py.detach(|| kerykeion_core::rendering::spreading::isotonic_non_decreasing(&values))
        .map_err(super::aspect_render_error)
}

#[pyfunction(signature = (*, angles, min_separation, half_extents))]
fn chart_spread(
    py: Python<'_>,
    angles: Vec<f64>,
    min_separation: f64,
    half_extents: Option<Vec<f64>>,
) -> PyResult<Vec<f64>> {
    py.detach(|| {
        kerykeion_core::rendering::spreading::spread_around_wheel(
            &angles,
            min_separation,
            half_extents.as_deref(),
        )
    })
    .map_err(super::aspect_render_error)
}

#[pyfunction]
#[pyo3(signature = (*, text, font_size))]
fn chart_text_width(py: Python<'_>, text: &str, font_size: f64) -> f64 {
    py.detach(|| kerykeion_core::rendering::glyph_metrics::estimate_text_width(text, font_size))
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn chart_escape_text(value: &Bound<'_, PyAny>) -> PyResult<String> {
    let value = value.str()?.extract::<String>()?;
    Ok(charts::escape_svg_text(&value))
}

#[pyfunction]
#[pyo3(signature = (*, hours, minutes, seconds))]
fn chart_hms(hours: i64, minutes: i64, seconds: i64) -> f64 {
    charts::time_components_to_decimal_hours(hours, minutes, seconds)
}

#[pyfunction]
#[pyo3(signature = (*, a, b))]
fn chart_degree_difference(a: f64, b: f64) -> PyResult<f64> {
    charts::degree_difference(a, b).map_err(super::aspect_render_error)
}

#[pyfunction]
#[pyo3(signature = (*, a, b))]
fn chart_degree_sum(a: f64, b: f64) -> f64 {
    charts::degree_sum(a, b)
}

#[pyfunction(signature = (*, offset))]
fn chart_offset(py: Python<'_>, offset: Option<&Bound<'_, PyAny>>) -> PyResult<f64> {
    let offset = offset
        .map(|value| {
            Ok::<_, PyErr>((
                value.getattr("days")?.extract()?,
                value.getattr("seconds")?.extract()?,
            ))
        })
        .transpose()?;
    charts::offset_components_to_decimal_hours(offset)
        .map_err(|error| crate::convert::core_error(py, error))
}

#[pyfunction]
#[pyo3(signature = (*, sign_index, radius, offset))]
fn chart_wheel_x(sign_index: f64, radius: f64, offset: f64) -> f64 {
    charts::wheel_x(sign_index, radius, offset)
}

#[pyfunction]
#[pyo3(signature = (*, sign_index, radius, offset))]
fn chart_wheel_y(sign_index: f64, radius: f64, offset: f64) -> f64 {
    charts::wheel_y(sign_index, radius, offset)
}

#[pyfunction]
#[pyo3(signature = (*, coord, positive_label, negative_label))]
fn chart_coordinate(coord: f64, positive_label: &str, negative_label: &str) -> PyResult<String> {
    info_rows::convert_coordinate_to_string(coord, positive_label, negative_label)
        .map_err(super::aspect_render_error)
}

/// Convert the public degree input once with Python's float semantics.
/// Conversion errors propagate before Core rounds and formats the angle.
#[pyfunction]
#[pyo3(signature = (*, dec, format_type))]
fn chart_degree_text(dec: &Bound<'_, PyAny>, format_type: &str) -> PyResult<String> {
    let dec = if dec.is_exact_instance_of::<PyFloat>() {
        dec.extract()?
    } else {
        dec.py().get_type::<PyFloat>().call1((dec,))?.extract()?
    };
    charts::convert_decimal_to_degree_string(dec, format_type).map_err(super::aspect_render_error)
}

#[pyfunction]
#[pyo3(signature = (*, label_width_px, radius_px, gutter_px))]
fn chart_label_separation(label_width_px: f64, radius_px: f64, gutter_px: f64) -> PyResult<f64> {
    charts::label_separation_degrees(label_width_px, radius_px, gutter_px)
        .map_err(super::aspect_render_error)
}

#[pyfunction]
#[pyo3(signature = (*, name, max_width, font_size))]
fn chart_abbreviate_name(name: &str, max_width: f64, font_size: f64) -> String {
    side_grids::abbreviate_point_name(name, max_width, font_size)
}

#[pyfunction]
#[pyo3(signature = (*, with_out_of_bounds))]
fn chart_gauquelin_width(with_out_of_bounds: bool) -> i64 {
    side_grids::gauquelin_column_width(with_out_of_bounds)
}

#[pyfunction]
#[pyo3(signature = (*, elongation))]
fn chart_moon_parameters(py: Python<'_>, elongation: f64) -> PyResult<Bound<'_, PyDict>> {
    let value = side_grids::calculate_moon_phase_chart_params(elongation)
        .map_err(|error| crate::convert::core_error(py, error))?;
    let result = PyDict::new(py);
    result.set_item("phase_angle", value.phase_angle)?;
    result.set_item("illuminated_fraction", value.illuminated_fraction)?;
    result.set_item("shadow_ellipse_rx", value.shadow_ellipse_rx)?;
    Ok(result)
}

#[pyfunction]
#[pyo3(signature = (*, elongation, latitude))]
fn chart_lunar_phase(py: Python<'_>, elongation: f64, latitude: f64) -> PyResult<String> {
    side_grids::make_lunar_phase(elongation, latitude)
        .map_err(|error| crate::convert::core_error(py, error))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(chart_isotonic, module)?)?;
    module.add_function(wrap_pyfunction!(chart_spread, module)?)?;
    module.add_function(wrap_pyfunction!(chart_text_width, module)?)?;
    module.add_function(wrap_pyfunction!(chart_escape_text, module)?)?;
    module.add_function(wrap_pyfunction!(chart_hms, module)?)?;
    module.add_function(wrap_pyfunction!(chart_degree_difference, module)?)?;
    module.add_function(wrap_pyfunction!(chart_degree_sum, module)?)?;
    module.add_function(wrap_pyfunction!(chart_offset, module)?)?;
    module.add_function(wrap_pyfunction!(chart_wheel_x, module)?)?;
    module.add_function(wrap_pyfunction!(chart_wheel_y, module)?)?;
    module.add_function(wrap_pyfunction!(chart_coordinate, module)?)?;
    module.add_function(wrap_pyfunction!(chart_degree_text, module)?)?;
    module.add_function(wrap_pyfunction!(chart_label_separation, module)?)?;
    module.add_function(wrap_pyfunction!(chart_abbreviate_name, module)?)?;
    module.add_function(wrap_pyfunction!(chart_gauquelin_width, module)?)?;
    module.add_function(wrap_pyfunction!(chart_moon_parameters, module)?)?;
    module.add_function(wrap_pyfunction!(chart_lunar_phase, module)?)
}
