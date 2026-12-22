//! Typed public chart utility inputs and public result construction.

mod grid_rows;

use crate::charts::distribution_weights;
use crate::convert::{core_error, extract_model};
use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::error::ErrorKind;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::{
    rendering::{
        aspect_grids::{
            AspectGridLayout, AspectListError, SuppliedAspectListLayout, SuppliedAspectSetting,
            draw_supplied_transit_aspect_list,
        },
        charts, info_rows, side_grids,
    },
    subjects::chart_data,
};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyInt, PyMapping};
use std::collections::HashSet;

/// Map chart rendering failures at the Python boundary.
fn error(py: Python<'_>, e: AspectListError) -> PyErr {
    super::drawer_fields::render_error(py, e)
}
fn number(value: &Bound<'_, PyAny>) -> PyResult<charts::StateNumber> {
    if value.is_instance_of::<PyInt>() {
        Ok(charts::StateNumber::Integer(value.extract()?))
    } else {
        Ok(charts::StateNumber::Float(value.extract()?))
    }
}
fn points(value: &Bound<'_, PyAny>) -> PyResult<Vec<ChartPoint>> {
    value
        .try_iter()?
        .map(|item| extract_model(&item?))
        .collect()
}
fn kind(py: Python<'_>, value: &str) -> PyResult<chart_data::ChartType> {
    chart_data::ChartType::parse(value).map_err(|e| core_error(py, e))
}

/// Only dictionaries request construction of the canonical celestial-point language model.
fn language_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if !value.is_instance_of::<PyDict>() {
        return Ok(value.clone());
    }
    value
        .py()
        .import("kerykeion.schemas.settings_models")?
        .getattr("KerykeionLanguageCelestialPointModel")?
        .call_method1("model_validate", (value,))
}

/// Prepare translations for utilities that actually render localized point names.
fn labels(value: &Bound<'_, PyAny>) -> PyResult<Translator> {
    let model = language_input(value)?;
    let fields: serde_json::Value = extract_model(&model)?;
    let pack = serde_json::json!({"celestial_points": fields});
    Translator::with_pack(ChartLanguage::En, &pack).map_err(|e| core_error(value.py(), e))
}

#[pyfunction]
#[pyo3(signature = (*, point, text_color))]
fn chart_utils_out_of_bounds_badge_svg(
    point: &Bound<'_, PyAny>,
    text_color: &str,
) -> PyResult<String> {
    let value = match point.getattr("is_out_of_bounds") {
        Ok(v) => v.extract::<Option<bool>>()?.unwrap_or(false),
        Err(e) if e.is_instance_of::<pyo3::exceptions::PyAttributeError>(point.py()) => false,
        Err(e) => return Err(e),
    };
    Ok(side_grids::out_of_bounds_badge_svg(value, text_color))
}
#[pyfunction]
#[pyo3(signature = (*, names, show_out_of_bounds, font_size))]
fn chart_utils_planet_grid_column_width(
    names: Vec<String>,
    show_out_of_bounds: bool,
    font_size: f64,
) -> i64 {
    side_grids::planet_grid_column_width_at_font(&names, show_out_of_bounds, font_size)
}
#[pyfunction]
#[pyo3(signature = (*, input_planet_name, celestial_point_language))]
fn chart_utils_get_decoded_kerykeion_celestial_point_name(
    input_planet_name: &str,
    celestial_point_language: &Bound<'_, PyAny>,
) -> PyResult<String> {
    Ok(side_grids::decode_grid_point_name(
        &labels(celestial_point_language)?,
        input_planet_name,
    ))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawZodiacSliceRequest<'py> {
    c1: Bound<'py, PyAny>,
    chart_type: pyo3::pybacked::PyBackedStr,
    seventh_house_degree_ut: f64,
    num: u8,
    r: Bound<'py, PyAny>,
    style: pyo3::pybacked::PyBackedStr,
    r#type: pyo3::pybacked::PyBackedStr,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_zodiac_slice<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawZodiacSliceRequest {
        c1: bound_c1,
        chart_type: bound_chart_type,
        seventh_house_degree_ut,
        num,
        r: bound_r,
        style: bound_style,
        r#type: bound_type,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "c1",
            "chart_type",
            "seventh_house_degree_ut",
            "num",
            "r",
            "style",
            "type",
        ],
        &[
            "c1",
            "chart_type",
            "seventh_house_degree_ut",
            "num",
            "r",
            "style",
            "type",
        ],
    )?;
    let c1 = &bound_c1;
    let chart_type = bound_chart_type.as_str();
    let r = &bound_r;
    let style = bound_style.as_str();
    let r#type = bound_type.as_str();
    Ok(charts::supplied_zodiac_slice(
        number(c1)?,
        kind(c1.py(), chart_type)?,
        seventh_house_degree_ut,
        num,
        number(r)?,
        style,
        r#type,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, boundaries, spans, reversed_wedges, minimum))]
fn chart_utils_separate_collapsed_wedges(
    py: Python<'_>,
    boundaries: Vec<f64>,
    spans: Vec<f64>,
    reversed_wedges: Vec<bool>,
    minimum: f64,
) -> PyResult<(Vec<f64>, Vec<f64>)> {
    py.detach(|| charts::separate_collapsed_wedges(&boundaries, &spans, &reversed_wedges, minimum))
        .map_err(|e| error(py, e))
}
#[pyfunction]
#[pyo3(signature = (*, r, seventh_house_degree_ut))]
fn chart_utils_draw_transit_ring_degree_steps(r: f64, seventh_house_degree_ut: f64) -> String {
    charts::draw_transit_ring_degree_steps(r, seventh_house_degree_ut)
}
#[pyfunction]
#[pyo3(signature = (*, r, c1, seventh_house_degree_ut, stroke_color))]
fn chart_utils_draw_degree_ring(
    r: f64,
    c1: f64,
    seventh_house_degree_ut: f64,
    stroke_color: &str,
) -> String {
    charts::draw_degree_ring(r, c1, seventh_house_degree_ut, stroke_color)
}
fn circle(
    r: &Bound<'_, PyAny>,
    offset: Option<charts::StateNumber>,
    stroke: &str,
    fill: &str,
    chart_type: &str,
    which: charts::StructuralCircle,
) -> PyResult<String> {
    charts::supplied_circle(
        which,
        number(r)?,
        offset,
        stroke,
        fill,
        kind(r.py(), chart_type)?,
    )
    .map_err(|e| error(r.py(), e))
}
#[pyfunction]
#[pyo3(signature = (*, r, stroke_color, fill_color))]
fn chart_utils_draw_background_circle(
    r: &Bound<'_, PyAny>,
    stroke_color: &str,
    fill_color: &str,
) -> PyResult<String> {
    circle(
        r,
        Some(charts::StateNumber::Integer(0)),
        stroke_color,
        fill_color,
        "Natal",
        charts::StructuralCircle::Background,
    )
}
#[pyfunction]
#[pyo3(signature = (*, r, stroke_color, chart_type, c1))]
fn chart_utils_draw_first_circle(
    r: &Bound<'_, PyAny>,
    stroke_color: &str,
    chart_type: &str,
    c1: Option<&Bound<'_, PyAny>>,
) -> PyResult<String> {
    circle(
        r,
        c1.map(number).transpose()?,
        stroke_color,
        "",
        chart_type,
        charts::StructuralCircle::First,
    )
}
#[pyfunction]
#[pyo3(signature = (*, r, stroke_color, fill_color, chart_type, c2))]
fn chart_utils_draw_second_circle(
    r: &Bound<'_, PyAny>,
    stroke_color: &str,
    fill_color: &str,
    chart_type: &str,
    c2: Option<&Bound<'_, PyAny>>,
) -> PyResult<String> {
    circle(
        r,
        c2.map(number).transpose()?,
        stroke_color,
        fill_color,
        chart_type,
        charts::StructuralCircle::Second,
    )
}
#[pyfunction]
#[pyo3(signature = (*, r, stroke_color, fill_color, chart_type, c3))]
fn chart_utils_draw_third_circle(
    r: &Bound<'_, PyAny>,
    stroke_color: &str,
    fill_color: &str,
    chart_type: &str,
    c3: &Bound<'_, PyAny>,
) -> PyResult<String> {
    circle(
        r,
        Some(number(c3)?),
        stroke_color,
        fill_color,
        chart_type,
        charts::StructuralCircle::Third,
    )
}
#[pyfunction]
#[pyo3(signature = (*, r, paper_1_color, zodiac_transit_ring_3_color))]
fn chart_utils_draw_transit_ring(
    r: &Bound<'_, PyAny>,
    paper_1_color: &str,
    zodiac_transit_ring_3_color: &str,
) -> PyResult<String> {
    circle(
        r,
        Some(charts::StateNumber::Integer(0)),
        zodiac_transit_ring_3_color,
        paper_1_color,
        "Transit",
        charts::StructuralCircle::Transit,
    )
}
#[pyfunction]
#[pyo3(signature = (*, location, max_length))]
fn chart_utils_format_location_string(location: &str, max_length: i64) -> String {
    info_rows::format_location_string_signed(location, max_length)
}

/// Format local civil time and expose malformed ISO text as a plain ValueError.
#[pyfunction]
#[pyo3(signature = (*, iso_datetime_string))]
fn chart_utils_format_datetime_with_timezone(
    py: Python<'_>,
    iso_datetime_string: &str,
) -> PyResult<String> {
    info_rows::format_datetime_with_timezone(iso_datetime_string).map_err(|e| match e {
        // The parser cause belongs to Core. Python's fromisoformat raises directly.
        AspectListError::Application(cause) if cause.kind() == ErrorKind::InvalidValue => {
            pyo3::exceptions::PyValueError::new_err(cause.to_string())
        }
        other => error(py, other),
    })
}
#[pyfunction]
#[pyo3(signature = (*, main_subject_houses_list, house_cusp_generale_name_label, text_color, x_position, y_position))]
fn chart_utils_draw_main_house_grid(
    main_subject_houses_list: &Bound<'_, PyAny>,
    house_cusp_generale_name_label: &str,
    text_color: &str,
    x_position: i64,
    y_position: i64,
) -> PyResult<String> {
    let p = points(main_subject_houses_list)?;
    side_grids::draw_main_house_grid(
        &p.iter().collect::<Vec<_>>(),
        house_cusp_generale_name_label,
        text_color,
        x_position,
        y_position,
    )
    .map_err(|e| error(main_subject_houses_list.py(), e))
}
#[pyfunction]
#[pyo3(signature = (*, secondary_subject_houses_list, house_cusp_generale_name_label, text_color, x_position, y_position))]
fn chart_utils_draw_secondary_house_grid(
    secondary_subject_houses_list: &Bound<'_, PyAny>,
    house_cusp_generale_name_label: &str,
    text_color: &str,
    x_position: i64,
    y_position: i64,
) -> PyResult<String> {
    let p = points(secondary_subject_houses_list)?;
    side_grids::draw_secondary_house_grid(
        &p.iter().collect::<Vec<_>>(),
        house_cusp_generale_name_label,
        text_color,
        x_position,
        y_position,
    )
    .map_err(|e| error(secondary_subject_houses_list.py(), e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawMainPlanetGridRequest<'py> {
    planets_and_houses_grid_title: pyo3::pybacked::PyBackedStr,
    subject_name: pyo3::pybacked::PyBackedStr,
    available_kerykeion_celestial_points: Bound<'py, PyAny>,
    chart_type: pyo3::pybacked::PyBackedStr,
    celestial_point_language: Bound<'py, PyAny>,
    text_color: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
    show_out_of_bounds: bool,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_main_planet_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawMainPlanetGridRequest {
        planets_and_houses_grid_title: bound_planets_and_houses_grid_title,
        subject_name: bound_subject_name,
        available_kerykeion_celestial_points: bound_available_kerykeion_celestial_points,
        chart_type: bound_chart_type,
        celestial_point_language: bound_celestial_point_language,
        text_color: bound_text_color,
        x_position,
        y_position,
        show_out_of_bounds,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "planets_and_houses_grid_title",
            "subject_name",
            "available_kerykeion_celestial_points",
            "chart_type",
            "celestial_point_language",
            "text_color",
            "x_position",
            "y_position",
            "show_out_of_bounds",
        ],
        &[
            "planets_and_houses_grid_title",
            "subject_name",
            "available_kerykeion_celestial_points",
            "chart_type",
            "celestial_point_language",
            "text_color",
            "x_position",
            "y_position",
            "show_out_of_bounds",
        ],
    )?;
    let planets_and_houses_grid_title = bound_planets_and_houses_grid_title.as_str();
    let subject_name = bound_subject_name.as_str();
    let available_kerykeion_celestial_points = &bound_available_kerykeion_celestial_points;
    let chart_type = bound_chart_type.as_str();
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let py = available_kerykeion_celestial_points.py();
    let p = points(available_kerykeion_celestial_points)?;
    let t = labels(celestial_point_language)?;
    side_grids::draw_main_planet_grid(
        &p.iter().collect::<Vec<_>>(),
        side_grids::PlanetGridOptions {
            title: planets_and_houses_grid_title,
            subject_name,
            chart_type: kind(py, chart_type)?,
            text_color,
            x_position,
            y_position,
            show_out_of_bounds,
        },
        &t,
    )
    .map_err(|e| error(py, e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawSecondaryPlanetGridRequest<'py> {
    planets_and_houses_grid_title: pyo3::pybacked::PyBackedStr,
    second_subject_name: pyo3::pybacked::PyBackedStr,
    second_subject_available_kerykeion_celestial_points: Bound<'py, PyAny>,
    chart_type: pyo3::pybacked::PyBackedStr,
    celestial_point_language: Bound<'py, PyAny>,
    text_color: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
    show_out_of_bounds: bool,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_secondary_planet_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawSecondaryPlanetGridRequest {
        planets_and_houses_grid_title: bound_planets_and_houses_grid_title,
        second_subject_name: bound_second_subject_name,
        second_subject_available_kerykeion_celestial_points:
            bound_second_subject_available_kerykeion_celestial_points,
        chart_type: bound_chart_type,
        celestial_point_language: bound_celestial_point_language,
        text_color: bound_text_color,
        x_position,
        y_position,
        show_out_of_bounds,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "planets_and_houses_grid_title",
            "second_subject_name",
            "second_subject_available_kerykeion_celestial_points",
            "chart_type",
            "celestial_point_language",
            "text_color",
            "x_position",
            "y_position",
            "show_out_of_bounds",
        ],
        &[
            "planets_and_houses_grid_title",
            "second_subject_name",
            "second_subject_available_kerykeion_celestial_points",
            "chart_type",
            "celestial_point_language",
            "text_color",
            "x_position",
            "y_position",
            "show_out_of_bounds",
        ],
    )?;
    let planets_and_houses_grid_title = bound_planets_and_houses_grid_title.as_str();
    let second_subject_name = bound_second_subject_name.as_str();
    let second_subject_available_kerykeion_celestial_points =
        &bound_second_subject_available_kerykeion_celestial_points;
    let chart_type = bound_chart_type.as_str();
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let py = second_subject_available_kerykeion_celestial_points.py();
    let p = points(second_subject_available_kerykeion_celestial_points)?;
    let t = labels(celestial_point_language)?;
    side_grids::draw_secondary_planet_grid(
        &p.iter().collect::<Vec<_>>(),
        side_grids::PlanetGridOptions {
            title: planets_and_houses_grid_title,
            subject_name: second_subject_name,
            chart_type: kind(py, chart_type)?,
            text_color,
            x_position,
            y_position,
            show_out_of_bounds,
        },
        &t,
    )
    .map_err(|e| error(py, e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawGauquelinUnifiedGridRequest<'py> {
    celestial_points: Bound<'py, PyAny>,
    text_color: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
    celestial_point_language: Option<Bound<'py, PyAny>>,
    plus_zone_color: pyo3::pybacked::PyBackedStr,
    show_out_of_bounds: bool,
}

#[pyfunction(signature=(**request))]
fn chart_utils_draw_gauquelin_unified_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawGauquelinUnifiedGridRequest {
        celestial_points: bound_celestial_points,
        text_color: bound_text_color,
        x_position,
        y_position,
        celestial_point_language: bound_celestial_point_language,
        plus_zone_color: bound_plus_zone_color,
        show_out_of_bounds,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "celestial_points",
            "text_color",
            "x_position",
            "y_position",
            "celestial_point_language",
            "plus_zone_color",
            "show_out_of_bounds",
        ],
        &[
            "celestial_points",
            "text_color",
            "x_position",
            "y_position",
            "celestial_point_language",
            "plus_zone_color",
            "show_out_of_bounds",
        ],
    )?;
    let celestial_points = &bound_celestial_points;
    let text_color = bound_text_color.as_str();
    let celestial_point_language = bound_celestial_point_language.as_ref();
    let plus_zone_color = bound_plus_zone_color.as_str();
    let py = celestial_points.py();
    let p = points(celestial_points)?;
    let t = celestial_point_language.map(labels).transpose()?;
    side_grids::draw_gauquelin_grid_with_ink(
        &p.iter().collect::<Vec<_>>(),
        text_color,
        x_position,
        y_position,
        show_out_of_bounds,
        t.as_ref(),
        plus_zone_color,
    )
    .map_err(|e| error(py, e))
}
#[pyfunction(signature=(*, r, inner_r, outer_r, seventh_house_degree_ut, color, gauquelin_cusps))]
fn chart_utils_draw_gauquelin_sectors(
    py: Python<'_>,
    r: f64,
    inner_r: f64,
    outer_r: f64,
    seventh_house_degree_ut: f64,
    color: &str,
    gauquelin_cusps: Option<Vec<f64>>,
) -> PyResult<String> {
    charts::draw_gauquelin_sectors(
        r,
        inner_r,
        outer_r,
        seventh_house_degree_ut,
        color,
        gauquelin_cusps.as_deref(),
    )
    .map_err(|e| error(py, e))
}
#[pyfunction(signature=(*, r, c1, c3, seventh_house_degree_ut, gauquelin_cusps))]
fn chart_utils_draw_gauquelin_sector_hit_areas(
    py: Python<'_>,
    r: &Bound<'_, PyAny>,
    c1: &Bound<'_, PyAny>,
    c3: &Bound<'_, PyAny>,
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<Vec<f64>>,
) -> PyResult<String> {
    charts::draw_gauquelin_sector_hit_areas_with_radii(
        number(r)?,
        number(c1)?,
        number(c3)?,
        seventh_house_degree_ut,
        gauquelin_cusps.as_deref(),
    )
    .map_err(|e| error(py, e))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawHouseSectorsRequest<'py> {
    r: Bound<'py, PyAny>,
    houses_list: Bound<'py, PyAny>,
    c1: Bound<'py, PyAny>,
    c3: Bound<'py, PyAny>,
    chart_type: pyo3::pybacked::PyBackedStr,
    external_view: bool,
    horoscope_id: Option<pyo3::pybacked::PyBackedStr>,
    seventh_house_abs_override: Option<f64>,
    outer_r_offset: Option<Bound<'py, PyAny>>,
    inner_r_offset: Option<Bound<'py, PyAny>>,
    quantize_offsets_to_whole_degrees: bool,
}

#[pyfunction(signature=(**request))]
fn chart_utils_draw_house_sectors<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawHouseSectorsRequest {
        r: bound_r,
        houses_list: bound_houses_list,
        c1: bound_c1,
        c3: bound_c3,
        chart_type: bound_chart_type,
        external_view: _external_view,
        horoscope_id: bound_horoscope_id,
        seventh_house_abs_override,
        outer_r_offset: bound_outer_r_offset,
        inner_r_offset: bound_inner_r_offset,
        quantize_offsets_to_whole_degrees,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "r",
            "houses_list",
            "c1",
            "c3",
            "chart_type",
            "external_view",
            "horoscope_id",
            "seventh_house_abs_override",
            "outer_r_offset",
            "inner_r_offset",
            "quantize_offsets_to_whole_degrees",
        ],
        &[
            "r",
            "houses_list",
            "c1",
            "c3",
            "chart_type",
            "external_view",
            "horoscope_id",
            "seventh_house_abs_override",
            "outer_r_offset",
            "inner_r_offset",
            "quantize_offsets_to_whole_degrees",
        ],
    )?;
    let r = &bound_r;
    let houses_list = &bound_houses_list;
    let c1 = &bound_c1;
    let c3 = &bound_c3;
    let chart_type = bound_chart_type.as_str();
    let horoscope_id = bound_horoscope_id.as_deref();
    let outer_r_offset = bound_outer_r_offset.as_ref();
    let inner_r_offset = bound_inner_r_offset.as_ref();
    let cusps = points(houses_list)?
        .into_iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    charts::supplied_house_sectors(charts::ClassicHouseSectorInput {
        radius: number(r)?,
        cusps: &cusps,
        c1: number(c1)?,
        c3: number(c3)?,
        kind: kind(r.py(), chart_type)?,
        owner: horoscope_id,
        seventh: seventh_house_abs_override,
        outer_offset: outer_r_offset.map(number).transpose()?,
        inner_offset: inner_r_offset.map(number).transpose()?,
        quantize: quantize_offsets_to_whole_degrees,
    })
    .map_err(|e| error(r.py(), e))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawHousesCuspsAndTextNumberRequest<'py> {
    r: f64,
    first_subject_houses_list: Bound<'py, PyAny>,
    standard_house_cusp_color: pyo3::pybacked::PyBackedStr,
    first_house_color: pyo3::pybacked::PyBackedStr,
    tenth_house_color: pyo3::pybacked::PyBackedStr,
    seventh_house_color: pyo3::pybacked::PyBackedStr,
    fourth_house_color: pyo3::pybacked::PyBackedStr,
    c1: f64,
    c3: f64,
    chart_type: pyo3::pybacked::PyBackedStr,
    second_subject_houses_list: Option<Bound<'py, PyAny>>,
    transit_house_cusp_color: Option<pyo3::pybacked::PyBackedStr>,
    external_view: bool,
}

#[pyfunction(signature=(**request))]
fn chart_utils_draw_houses_cusps_and_text_number<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawHousesCuspsAndTextNumberRequest {
        r,
        first_subject_houses_list: bound_first_subject_houses_list,
        standard_house_cusp_color: bound_standard_house_cusp_color,
        first_house_color: bound_first_house_color,
        tenth_house_color: bound_tenth_house_color,
        seventh_house_color: bound_seventh_house_color,
        fourth_house_color: bound_fourth_house_color,
        c1,
        c3,
        chart_type: bound_chart_type,
        second_subject_houses_list: bound_second_subject_houses_list,
        transit_house_cusp_color: bound_transit_house_cusp_color,
        external_view,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "r",
            "first_subject_houses_list",
            "standard_house_cusp_color",
            "first_house_color",
            "tenth_house_color",
            "seventh_house_color",
            "fourth_house_color",
            "c1",
            "c3",
            "chart_type",
            "second_subject_houses_list",
            "transit_house_cusp_color",
            "external_view",
        ],
        &[
            "r",
            "first_subject_houses_list",
            "standard_house_cusp_color",
            "first_house_color",
            "tenth_house_color",
            "seventh_house_color",
            "fourth_house_color",
            "c1",
            "c3",
            "chart_type",
            "second_subject_houses_list",
            "transit_house_cusp_color",
            "external_view",
        ],
    )?;
    let first_subject_houses_list = &bound_first_subject_houses_list;
    let standard_house_cusp_color = bound_standard_house_cusp_color.as_str();
    let first_house_color = bound_first_house_color.as_str();
    let tenth_house_color = bound_tenth_house_color.as_str();
    let seventh_house_color = bound_seventh_house_color.as_str();
    let fourth_house_color = bound_fourth_house_color.as_str();
    let chart_type = bound_chart_type.as_str();
    let second_subject_houses_list = bound_second_subject_houses_list.as_ref();
    let transit_house_cusp_color = bound_transit_house_cusp_color.as_deref();
    let first = points(first_subject_houses_list)?;
    let second = second_subject_houses_list.map(points).transpose()?;
    let secondary = second.as_ref().map(|v| v.iter().collect::<Vec<_>>());
    charts::supplied_house_cusps(
        &first.iter().collect::<Vec<_>>(),
        secondary.as_deref(),
        charts::ClassicCuspPalette {
            standard: standard_house_cusp_color,
            axis: [
                first_house_color,
                tenth_house_color,
                seventh_house_color,
                fourth_house_color,
            ],
            transit: transit_house_cusp_color,
        },
        charts::ClassicCuspLayout {
            radius: r,
            c1,
            c3,
            external: external_view,
        },
        kind(py, chart_type)?,
    )
    .map_err(|e| error(py, e))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawHouseComparisonGridRequest<'py> {
    house_comparison: Bound<'py, PyAny>,
    celestial_point_language: Bound<'py, PyAny>,
    active_points: Vec<String>,
    points_owner_subject_number: u8,
    text_color: pyo3::pybacked::PyBackedStr,
    house_position_comparison_label: pyo3::pybacked::PyBackedStr,
    return_point_label: pyo3::pybacked::PyBackedStr,
    return_label: pyo3::pybacked::PyBackedStr,
    radix_label: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_house_comparison_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawHouseComparisonGridRequest {
        house_comparison: bound_house_comparison,
        celestial_point_language: bound_celestial_point_language,
        active_points,
        points_owner_subject_number,
        text_color: bound_text_color,
        house_position_comparison_label: bound_house_position_comparison_label,
        return_point_label: bound_return_point_label,
        return_label: bound_return_label,
        radix_label: bound_radix_label,
        x_position,
        y_position,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "house_comparison",
            "celestial_point_language",
            "active_points",
            "points_owner_subject_number",
            "text_color",
            "house_position_comparison_label",
            "return_point_label",
            "return_label",
            "radix_label",
            "x_position",
            "y_position",
        ],
        &[
            "house_comparison",
            "celestial_point_language",
            "active_points",
            "points_owner_subject_number",
            "text_color",
            "house_position_comparison_label",
            "return_point_label",
            "return_label",
            "radix_label",
            "x_position",
            "y_position",
        ],
    )?;
    let house_comparison = &bound_house_comparison;
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let house_position_comparison_label = bound_house_position_comparison_label.as_str();
    let return_point_label = bound_return_point_label.as_str();
    let return_label = bound_return_label.as_str();
    let radix_label = bound_radix_label.as_str();
    let active_points: HashSet<String> = active_points.into_iter().collect();
    let c = extract_model(house_comparison)?;
    let t = labels(celestial_point_language)?;
    side_grids::draw_house_comparison_grid(
        &c,
        &active_points,
        side_grids::ComparisonGridOptions {
            owner_subject_number: points_owner_subject_number,
            text_color,
            title: house_position_comparison_label,
            x_position,
            y_position,
        },
        return_point_label,
        [return_label, radix_label],
        &t,
    )
    .map_err(|e| error(house_comparison.py(), e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawSingleHouseComparisonGridRequest<'py> {
    house_comparison: Bound<'py, PyAny>,
    celestial_point_language: Bound<'py, PyAny>,
    active_points: Vec<String>,
    points_owner_subject_number: u8,
    text_color: pyo3::pybacked::PyBackedStr,
    house_position_comparison_label: pyo3::pybacked::PyBackedStr,
    return_point_label: pyo3::pybacked::PyBackedStr,
    natal_house_label: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_single_house_comparison_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawSingleHouseComparisonGridRequest {
        house_comparison: bound_house_comparison,
        celestial_point_language: bound_celestial_point_language,
        active_points,
        points_owner_subject_number,
        text_color: bound_text_color,
        house_position_comparison_label: bound_house_position_comparison_label,
        return_point_label: bound_return_point_label,
        natal_house_label: bound_natal_house_label,
        x_position,
        y_position,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "house_comparison",
            "celestial_point_language",
            "active_points",
            "points_owner_subject_number",
            "text_color",
            "house_position_comparison_label",
            "return_point_label",
            "natal_house_label",
            "x_position",
            "y_position",
        ],
        &[
            "house_comparison",
            "celestial_point_language",
            "active_points",
            "points_owner_subject_number",
            "text_color",
            "house_position_comparison_label",
            "return_point_label",
            "natal_house_label",
            "x_position",
            "y_position",
        ],
    )?;
    let house_comparison = &bound_house_comparison;
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let house_position_comparison_label = bound_house_position_comparison_label.as_str();
    let return_point_label = bound_return_point_label.as_str();
    let natal_house_label = bound_natal_house_label.as_str();
    let active_points: HashSet<String> = active_points.into_iter().collect();
    let c = extract_model(house_comparison)?;
    let t = labels(celestial_point_language)?;
    side_grids::draw_single_house_comparison_grid(
        &c,
        &active_points,
        side_grids::ComparisonGridOptions {
            owner_subject_number: points_owner_subject_number,
            text_color,
            title: house_position_comparison_label,
            x_position,
            y_position,
        },
        return_point_label,
        natal_house_label,
        &t,
    )
    .map_err(|e| error(house_comparison.py(), e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawCuspComparisonGridRequest<'py> {
    house_comparison: Bound<'py, PyAny>,
    celestial_point_language: Bound<'py, PyAny>,
    cusps_owner_subject_number: u8,
    text_color: pyo3::pybacked::PyBackedStr,
    cusp_position_comparison_label: pyo3::pybacked::PyBackedStr,
    owner_cusp_label: pyo3::pybacked::PyBackedStr,
    projected_house_label: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_cusp_comparison_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawCuspComparisonGridRequest {
        house_comparison: bound_house_comparison,
        celestial_point_language: bound_celestial_point_language,
        cusps_owner_subject_number,
        text_color: bound_text_color,
        cusp_position_comparison_label: bound_cusp_position_comparison_label,
        owner_cusp_label: bound_owner_cusp_label,
        projected_house_label: bound_projected_house_label,
        x_position,
        y_position,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "house_comparison",
            "celestial_point_language",
            "cusps_owner_subject_number",
            "text_color",
            "cusp_position_comparison_label",
            "owner_cusp_label",
            "projected_house_label",
            "x_position",
            "y_position",
        ],
        &[
            "house_comparison",
            "celestial_point_language",
            "cusps_owner_subject_number",
            "text_color",
            "cusp_position_comparison_label",
            "owner_cusp_label",
            "projected_house_label",
            "x_position",
            "y_position",
        ],
    )?;
    let house_comparison = &bound_house_comparison;
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let cusp_position_comparison_label = bound_cusp_position_comparison_label.as_str();
    let owner_cusp_label = bound_owner_cusp_label.as_str();
    let projected_house_label = bound_projected_house_label.as_str();
    let c = extract_model(house_comparison)?;
    let _t = labels(celestial_point_language)?;
    side_grids::draw_cusp_comparison_grid(
        &c,
        side_grids::ComparisonGridOptions {
            owner_subject_number: cusps_owner_subject_number,
            text_color,
            title: cusp_position_comparison_label,
            x_position,
            y_position,
        },
        owner_cusp_label,
        projected_house_label,
    )
    .map_err(|e| error(house_comparison.py(), e))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawSingleCuspComparisonGridRequest<'py> {
    house_comparison: Bound<'py, PyAny>,
    celestial_point_language: Bound<'py, PyAny>,
    cusps_owner_subject_number: u8,
    text_color: pyo3::pybacked::PyBackedStr,
    cusp_position_comparison_label: pyo3::pybacked::PyBackedStr,
    owner_cusp_label: pyo3::pybacked::PyBackedStr,
    projected_house_label: pyo3::pybacked::PyBackedStr,
    x_position: i64,
    y_position: i64,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_utils_draw_single_cusp_comparison_grid<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawSingleCuspComparisonGridRequest {
        house_comparison: bound_house_comparison,
        celestial_point_language: bound_celestial_point_language,
        cusps_owner_subject_number,
        text_color: bound_text_color,
        cusp_position_comparison_label: bound_cusp_position_comparison_label,
        owner_cusp_label: bound_owner_cusp_label,
        projected_house_label: bound_projected_house_label,
        x_position,
        y_position,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "house_comparison",
            "celestial_point_language",
            "cusps_owner_subject_number",
            "text_color",
            "cusp_position_comparison_label",
            "owner_cusp_label",
            "projected_house_label",
            "x_position",
            "y_position",
        ],
        &[
            "house_comparison",
            "celestial_point_language",
            "cusps_owner_subject_number",
            "text_color",
            "cusp_position_comparison_label",
            "owner_cusp_label",
            "projected_house_label",
            "x_position",
            "y_position",
        ],
    )?;
    let house_comparison = &bound_house_comparison;
    let celestial_point_language = &bound_celestial_point_language;
    let text_color = bound_text_color.as_str();
    let cusp_position_comparison_label = bound_cusp_position_comparison_label.as_str();
    let owner_cusp_label = bound_owner_cusp_label.as_str();
    let projected_house_label = bound_projected_house_label.as_str();
    let c = extract_model(house_comparison)?;
    let _t = labels(celestial_point_language)?;
    side_grids::draw_single_cusp_comparison_grid(
        &c,
        side_grids::ComparisonGridOptions {
            owner_subject_number: cusps_owner_subject_number,
            text_color,
            title: cusp_position_comparison_label,
            x_position,
            y_position,
        },
        owner_cusp_label,
        projected_house_label,
    )
    .map_err(|e| error(house_comparison.py(), e))
}

fn aspect(value: &Bound<'_, PyAny>) -> PyResult<kerykeion_core::analysis::aspects::Aspect> {
    let model = if value.is_instance_of::<PyDict>() {
        crate::convert::validate_fields(value.py(), "AspectModel", value)?
    } else {
        value.clone()
    };
    extract_model(&model)
}
fn aspects(value: &Bound<'_, PyAny>) -> PyResult<Vec<kerykeion_core::analysis::aspects::Aspect>> {
    value.try_iter()?.map(|v| aspect(&v?)).collect()
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsDrawAspectLineRequest<'py> {
    r: f64,
    ar: f64,
    aspect: Bound<'py, PyAny>,
    color: pyo3::pybacked::PyBackedStr,
    seventh_house_degree_ut: f64,
    show_aspect_icon: bool,
    rendered_icon_positions: Option<Bound<'py, pyo3::types::PyList>>,
    icon_collision_threshold: f64,
    show_aspect_movement: bool,
}

#[pyfunction(signature=(**request))]
fn chart_utils_draw_aspect_line<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartUtilsDrawAspectLineRequest {
        r,
        ar,
        aspect: bound_aspect,
        color: bound_color,
        seventh_house_degree_ut,
        show_aspect_icon,
        rendered_icon_positions: bound_rendered_icon_positions,
        icon_collision_threshold,
        show_aspect_movement,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "r",
            "ar",
            "aspect",
            "color",
            "seventh_house_degree_ut",
            "show_aspect_icon",
            "rendered_icon_positions",
            "icon_collision_threshold",
            "show_aspect_movement",
        ],
        &[
            "r",
            "ar",
            "aspect",
            "color",
            "seventh_house_degree_ut",
            "show_aspect_icon",
            "rendered_icon_positions",
            "icon_collision_threshold",
            "show_aspect_movement",
        ],
    )?;
    let aspect = &bound_aspect;
    let color = bound_color.as_str();
    let rendered_icon_positions = bound_rendered_icon_positions.as_ref();
    let a = self::aspect(aspect)?;
    let mut positions: Vec<(f64, f64, i64)> = rendered_icon_positions
        .map(|v| v.extract())
        .transpose()?
        .unwrap_or_default();
    let initial_count = positions.len();
    let result = py.detach(|| {
        charts::supplied_aspect_line(
            &a,
            color,
            charts::ClassicAspectLineLayout {
                radius: r,
                aspect_ring: ar,
                seventh_house_degree_ut,
                show_aspect_icons: show_aspect_icon,
                show_aspect_movement,
            },
            &mut positions,
            icon_collision_threshold,
        )
    });
    if let Some(target) = rendered_icon_positions {
        for value in positions.into_iter().skip(initial_count) {
            target.append(value)?;
        }
    }
    result.map_err(|e| error(py, e))
}

/// Draw a triangular grid with its lower-left origin in SVG pixels.
#[pyfunction(signature=(*, stroke_color, available_planets, aspects, x_start, y_start, aspects_settings))]
fn chart_utils_draw_aspect_grid(
    stroke_color: &str,
    available_planets: &Bound<'_, PyAny>,
    aspects: &Bound<'_, PyAny>,
    x_start: i64,
    y_start: i64,
    aspects_settings: Option<&Bound<'_, PyAny>>,
) -> PyResult<String> {
    grid_rows::render(
        stroke_color,
        available_planets,
        aspects,
        AspectGridLayout::Triangular {
            x: x_start,
            y: y_start,
        },
        aspects_settings,
    )
}

/// Complete rectangular grid request after Python has applied the layout defaults.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct TransitGridRequest<'py> {
    /// SVG stroke color for cell outlines.
    stroke_color: pyo3::pybacked::PyBackedStr,
    /// Point rows in caller order.
    available_planets: Bound<'py, PyAny>,
    /// Computed aspects with ordered endpoint IDs.
    aspects: Bound<'py, PyAny>,
    /// Left origin in pixels.
    x_indent: i64,
    /// Top origin in pixels.
    y_indent: i64,
    /// Signed cell edge in pixels.
    box_size: i64,
    /// `None` disables filtering; an empty sequence selects no aspects.
    aspects_settings: Option<Bound<'py, PyAny>>,
}

/// Draw the ordered transit grid without reinterpreting the supplied endpoint keys.
#[pyfunction(signature=(**request))]
fn chart_utils_draw_transit_aspect_grid<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<String> {
    let input = crate::convert::request::extract_complete::<TransitGridRequest>(
        py,
        request,
        &[
            "stroke_color",
            "available_planets",
            "aspects",
            "x_indent",
            "y_indent",
            "box_size",
            "aspects_settings",
        ],
    )?;
    grid_rows::render(
        input.stroke_color.as_str(),
        &input.available_planets,
        &input.aspects,
        AspectGridLayout::Rectangular {
            x: input.x_indent,
            y: input.y_indent,
            cell_size: input.box_size,
        },
        input.aspects_settings.as_ref(),
    )
}

/// Public transit list inputs with signed layout parameters.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct TransitListRequest<'py> {
    /// Heading to escape when rendering the list.
    grid_title: pyo3::pybacked::PyBackedStr,
    /// Ordered aspect models or dictionaries.
    aspects_list: Bound<'py, PyAny>,
    /// A language model, dictionary or sequence supplied by the caller.
    celestial_point_language: Bound<'py, PyAny>,
    /// Entries used to choose an aspect symbol by name.
    aspects_settings: Bound<'py, PyAny>,
    /// Initial row capacity before wrapping.
    aspects_per_column: i64,
    /// Horizontal column stride in pixels.
    column_width: i64,
    /// Signed row stride in pixels; zero is a layout error.
    line_height: i64,
    /// Column threshold for bottom alignment.
    max_columns: i64,
    /// Optional total chart height in pixels.
    chart_height: Option<f64>,
    /// List origin along the horizontal axis in pixels.
    x_offset: i64,
    /// List origin along the vertical axis in pixels.
    y_offset: i64,
}

/// Validate language dictionaries before aspect conversion and Core layout errors.
#[pyfunction(signature=(**request))]
fn chart_utils_draw_transit_aspect_list<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<String> {
    let input = crate::convert::request::extract_complete::<TransitListRequest>(
        py,
        request,
        &[
            "grid_title",
            "aspects_list",
            "celestial_point_language",
            "aspects_settings",
            "aspects_per_column",
            "column_width",
            "line_height",
            "max_columns",
            "chart_height",
            "x_offset",
            "y_offset",
        ],
    )?;
    // The list draws glyphs, not translated point names. No translator is needed.
    language_input(&input.celestial_point_language)?;
    let rows = aspects(&input.aspects_list)?;
    let settings = extract_model::<Vec<SuppliedAspectSetting>>(&input.aspects_settings)?;
    draw_supplied_transit_aspect_list(
        input.grid_title.as_str(),
        &rows,
        &settings,
        SuppliedAspectListLayout {
            aspects_per_column: input.aspects_per_column,
            column_width: input.column_width,
            line_height: input.line_height,
            max_columns: input.max_columns,
            chart_height: input.chart_height,
            x_offset: input.x_offset,
            y_offset: input.y_offset,
        },
    )
    .map_err(|e| error(py, e))
}

fn optional_attribute<'py>(
    value: &Bound<'py, PyAny>,
    name: &str,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    match value.getattr(name) {
        Ok(field) if field.is_none() => Ok(None),
        Ok(field) => Ok(Some(field)),
        Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(value.py()) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn distribution_sign(point: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
    let Some(sign) = optional_attribute(point, "sign_num")? else {
        return Ok(None);
    };
    match sign.extract() {
        Ok(sign) => Ok(Some(sign)),
        Err(error) if error.is_instance_of::<pyo3::exceptions::PyOverflowError>(sign.py()) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn distribution_points(
    subject: &Bound<'_, PyAny>,
    names: &[String],
    include_stars: bool,
) -> PyResult<chart_data::DistributionPoints> {
    let mut points = chart_data::DistributionPoints::default();
    for name in names {
        if let Some(point) = optional_attribute(subject, name)?
            && let Some(sign) = distribution_sign(&point)?
        {
            points.ordinary.push((name.clone(), sign));
        }
    }
    if include_stars && let Some(stars) = optional_attribute(subject, "fixed_stars")? {
        for star in stars.try_iter()? {
            let star = star?;
            let name = star.getattr("name")?.extract()?;
            if let Some(sign) = distribution_sign(&star)? {
                points.stars.push((name, sign));
            }
        }
    }
    Ok(points)
}

struct DistributionCall<'a, 'py> {
    names: Vec<String>,
    method: Option<&'a str>,
    custom_weights: Option<&'a Bound<'py, PyMapping>>,
    default_weights: &'a Bound<'py, PyMapping>,
    include_stars: bool,
    percentages: bool,
    quality: bool,
}

impl<'py> DistributionCall<'_, 'py> {
    fn calculate(
        self,
        first: &Bound<'py, PyAny>,
        second: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let py = first.py();
        let method =
            chart_data::DistributionMethod::from_factory_input(self.method.unwrap_or_default());
        let names: Vec<_> = self.names.iter().map(|name| name.to_lowercase()).collect();
        let custom = self
            .custom_weights
            .map(|mapping| distribution_weights(mapping, true))
            .transpose()?;
        let defaults = (method == chart_data::DistributionMethod::Weighted)
            .then(|| distribution_weights(self.default_weights, false))
            .transpose()?;
        let first = distribution_points(first, &names, self.include_stars)?;
        let second = second
            .map(|subject| distribution_points(subject, &names, self.include_stars))
            .transpose()?;
        let totals = py.detach(|| {
            chart_data::calculate_projected_distribution(
                &first,
                second.as_ref(),
                method,
                custom.as_ref(),
                defaults,
                self.percentages,
                self.quality,
            )
        });
        let result = PyDict::new(py);
        for (key, total) in totals {
            result.set_item(key, total)?;
        }
        Ok(result)
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsCalculateElementPointsRequest<'py> {
    _planets_settings: Bound<'py, PyAny>,
    celestial_points_names: Vec<String>,
    subject: Bound<'py, PyAny>,
    method: Option<pyo3::pybacked::PyBackedStr>,
    custom_weights: Option<Bound<'py, PyMapping>>,
    include_fixed_stars: bool,
    default_weights: Bound<'py, PyMapping>,
}

#[pyfunction(signature = (**request))]
fn chart_utils_calculate_element_points<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let ChartUtilsCalculateElementPointsRequest {
        _planets_settings: bound_planets_settings,
        celestial_points_names,
        subject: bound_subject,
        method: bound_method,
        custom_weights: bound_custom_weights,
        include_fixed_stars,
        default_weights: bound_default_weights,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "default_weights",
        ],
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "default_weights",
        ],
    )?;
    let _planets_settings = &bound_planets_settings;
    let subject = &bound_subject;
    let method = bound_method.as_deref();
    let custom_weights = bound_custom_weights.as_ref();
    let default_weights = &bound_default_weights;
    DistributionCall {
        names: celestial_points_names,
        method,
        custom_weights,
        default_weights,
        include_stars: include_fixed_stars,
        percentages: false,
        quality: false,
    }
    .calculate(subject, None)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsCalculateQualityPointsRequest<'py> {
    _planets_settings: Bound<'py, PyAny>,
    celestial_points_names: Vec<String>,
    subject: Bound<'py, PyAny>,
    method: Option<pyo3::pybacked::PyBackedStr>,
    custom_weights: Option<Bound<'py, PyMapping>>,
    include_fixed_stars: bool,
    default_weights: Bound<'py, PyMapping>,
}

#[pyfunction(signature = (**request))]
fn chart_utils_calculate_quality_points<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let ChartUtilsCalculateQualityPointsRequest {
        _planets_settings: bound_planets_settings,
        celestial_points_names,
        subject: bound_subject,
        method: bound_method,
        custom_weights: bound_custom_weights,
        include_fixed_stars,
        default_weights: bound_default_weights,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "default_weights",
        ],
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "default_weights",
        ],
    )?;
    let _planets_settings = &bound_planets_settings;
    let subject = &bound_subject;
    let method = bound_method.as_deref();
    let custom_weights = bound_custom_weights.as_ref();
    let default_weights = &bound_default_weights;
    DistributionCall {
        names: celestial_points_names,
        method,
        custom_weights,
        default_weights,
        include_stars: include_fixed_stars,
        percentages: false,
        quality: true,
    }
    .calculate(subject, None)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsCalculateSynastryElementPointsRequest<'py> {
    _planets_settings: Bound<'py, PyAny>,
    celestial_points_names: Vec<String>,
    subject1: Bound<'py, PyAny>,
    subject2: Bound<'py, PyAny>,
    method: Option<pyo3::pybacked::PyBackedStr>,
    custom_weights: Option<Bound<'py, PyMapping>>,
    include_fixed_stars: bool,
    as_percentages: bool,
    default_weights: Bound<'py, PyMapping>,
}

#[pyfunction(signature = (**request))]
fn chart_utils_calculate_synastry_element_points<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let ChartUtilsCalculateSynastryElementPointsRequest {
        _planets_settings: bound_planets_settings,
        celestial_points_names,
        subject1: bound_subject1,
        subject2: bound_subject2,
        method: bound_method,
        custom_weights: bound_custom_weights,
        include_fixed_stars,
        as_percentages,
        default_weights: bound_default_weights,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject1",
            "subject2",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "as_percentages",
            "default_weights",
        ],
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject1",
            "subject2",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "as_percentages",
            "default_weights",
        ],
    )?;
    let _planets_settings = &bound_planets_settings;
    let subject1 = &bound_subject1;
    let subject2 = &bound_subject2;
    let method = bound_method.as_deref();
    let custom_weights = bound_custom_weights.as_ref();
    let default_weights = &bound_default_weights;
    DistributionCall {
        names: celestial_points_names,
        method,
        custom_weights,
        default_weights,
        include_stars: include_fixed_stars,
        percentages: as_percentages,
        quality: false,
    }
    .calculate(subject1, Some(subject2))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartUtilsCalculateSynastryQualityPointsRequest<'py> {
    _planets_settings: Bound<'py, PyAny>,
    celestial_points_names: Vec<String>,
    subject1: Bound<'py, PyAny>,
    subject2: Bound<'py, PyAny>,
    method: Option<pyo3::pybacked::PyBackedStr>,
    custom_weights: Option<Bound<'py, PyMapping>>,
    include_fixed_stars: bool,
    as_percentages: bool,
    default_weights: Bound<'py, PyMapping>,
}

#[pyfunction(signature = (**request))]
fn chart_utils_calculate_synastry_quality_points<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let ChartUtilsCalculateSynastryQualityPointsRequest {
        _planets_settings: bound_planets_settings,
        celestial_points_names,
        subject1: bound_subject1,
        subject2: bound_subject2,
        method: bound_method,
        custom_weights: bound_custom_weights,
        include_fixed_stars,
        as_percentages,
        default_weights: bound_default_weights,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject1",
            "subject2",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "as_percentages",
            "default_weights",
        ],
        &[
            "_planets_settings",
            "celestial_points_names",
            "subject1",
            "subject2",
            "method",
            "custom_weights",
            "include_fixed_stars",
            "as_percentages",
            "default_weights",
        ],
    )?;
    let _planets_settings = &bound_planets_settings;
    let subject1 = &bound_subject1;
    let subject2 = &bound_subject2;
    let method = bound_method.as_deref();
    let custom_weights = bound_custom_weights.as_ref();
    let default_weights = &bound_default_weights;
    DistributionCall {
        names: celestial_points_names,
        method,
        custom_weights,
        default_weights,
        include_stars: include_fixed_stars,
        percentages: as_percentages,
        quality: true,
    }
    .calculate(subject1, Some(subject2))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        chart_utils_out_of_bounds_badge_svg,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_planet_grid_column_width,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_get_decoded_kerykeion_celestial_point_name,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_zodiac_slice, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_separate_collapsed_wedges,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_house_sectors, module)?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_aspect_line, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_transit_ring_degree_steps,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_degree_ring, module)?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_transit_ring, module)?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_first_circle, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_background_circle,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_second_circle, module)?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_third_circle, module)?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_aspect_grid, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_houses_cusps_and_text_number,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_transit_aspect_list,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_main_house_grid, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_secondary_house_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_gauquelin_unified_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(chart_utils_draw_main_planet_grid, module)?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_secondary_planet_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_transit_aspect_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_format_location_string,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_format_datetime_with_timezone,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_calculate_element_points,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_calculate_synastry_element_points,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_house_comparison_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_single_house_comparison_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_cusp_comparison_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_single_cusp_comparison_grid,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_calculate_quality_points,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_calculate_synastry_quality_points,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_gauquelin_sectors,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        chart_utils_draw_gauquelin_sector_hit_areas,
        module
    )?)?;
    Ok(())
}
