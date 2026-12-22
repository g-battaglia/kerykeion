//! One-pass typed boundaries for the public classic and modern wheel helpers.

use crate::convert::extract_model;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::charts::{self, ClassicPointSetting};
use kerykeion_core::rendering::modern_profiles::{ModernRowConfig, ModernScaleConfig};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// One captured application logger, shared by public helpers and full drawers.
pub(super) struct ClassicLayoutLogger(Option<Py<PyAny>>);

impl ClassicLayoutLogger {
    pub(super) fn capture(py: Python<'_>) -> PyResult<Self> {
        let logger = crate::diagnostics::python_logger(py, "kerykeion.charts.draw_planets")?;
        let enabled: bool = logger.call_method1("isEnabledFor", (10,))?.extract()?;
        Ok(Self(enabled.then(|| logger.unbind())))
    }

    pub(super) fn enabled(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn emit(
        &self,
        record: &charts::ClassicLayoutDiagnostic,
    ) -> Result<(), kerykeion_core::rendering::aspect_grids::AspectListError> {
        let Some(logger) = &self.0 else {
            return Ok(());
        };
        Python::attach(|py| {
            logger
                .bind(py)
                .call_method1("debug", (&record.message,))
                .map(|_| ())
                .map_err(|error| {
                    kerykeion_core::rendering::aspect_grids::AspectListError::Application(
                        crate::convert::callback_error(error),
                    )
                })
        })
    }
}

fn points(value: &Bound<'_, PyAny>) -> PyResult<Vec<ChartPoint>> {
    value.try_iter()?.map(|v| extract_model(&v?)).collect()
}

#[pyfunction]
#[pyo3(signature = (*, point, show_motion_state))]
fn chart_motion_marker(
    point: &Bound<'_, PyAny>,
    show_motion_state: bool,
) -> PyResult<Option<&'static str>> {
    let point: ChartPoint = extract_model(point)?;
    Ok(kerykeion_core::rendering::modern_profiles::modern_motion_marker(&point, show_motion_state))
}

#[pyfunction]
#[pyo3(signature = (*, planet_scale_base, degrees_font_size, sign_scale_base, minutes_font_size, rx_font_size))]
fn chart_cluster_scale(
    py: Python<'_>,
    planet_scale_base: f64,
    degrees_font_size: f64,
    sign_scale_base: f64,
    minutes_font_size: f64,
    rx_font_size: f64,
) -> PyResult<Bound<'_, PyDict>> {
    let c = ModernScaleConfig {
        planet_scale_base,
        degrees_font_size,
        sign_scale_base,
        minutes_font_size,
        rx_font_size,
    };
    let result = PyDict::new(py);
    for (key, field) in [
        ("planet_scale_base", c.planet_scale_base),
        ("degrees_font_size", c.degrees_font_size),
        ("sign_scale_base", c.sign_scale_base),
        ("minutes_font_size", c.minutes_font_size),
        ("rx_font_size", c.rx_font_size),
    ] {
        result.set_item(key, field)?;
    }
    Ok(result)
}

#[pyfunction]
#[pyo3(signature = (*, glyph_y, degrees_y, sign_y, minutes_y, rx_y))]
fn chart_cluster_rows(
    py: Python<'_>,
    glyph_y: f64,
    degrees_y: f64,
    sign_y: f64,
    minutes_y: f64,
    rx_y: f64,
) -> PyResult<Bound<'_, PyDict>> {
    let c = ModernRowConfig {
        glyph_y,
        degrees_y,
        sign_y,
        minutes_y,
        rx_y,
    };
    let result = PyDict::new(py);
    for (key, field) in [
        ("glyph_y", c.glyph_y),
        ("degrees_y", c.degrees_y),
        ("sign_y", c.sign_y),
        ("minutes_y", c.minutes_y),
        ("rx_y", c.rx_y),
    ] {
        result.set_item(key, field)?;
    }
    Ok(result)
}

#[pyfunction]
#[pyo3(signature = (*, indicator))]
fn chart_cluster_indicator<'py>(
    indicator: Option<&Bound<'py, PyDict>>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    // This declaration's public method returns a shallow dictionary copy. Keep
    // all caller fields and their public object types; there is no arithmetic
    // or application dispatch in this boundary representation conversion.
    indicator.map(PyDictMethods::copy).transpose()
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartModernSingleRequest<'py> {
    planets: Bound<'py, PyAny>,
    houses: Bound<'py, PyAny>,
    aspects_list: Bound<'py, PyAny>,
    seventh_house_degree_ut: f64,
    planets_settings: Bound<'py, PyAny>,
    aspects_settings: Bound<'py, PyAny>,
    show_zodiac_background_ring: bool,
    show_motion_state: bool,
    show_aspect_movement: bool,
    gauquelin_sectors: bool,
    gauquelin_cusps: Option<Vec<f64>>,
    glyph_size: pyo3::pybacked::PyBackedStr,
}

#[pyfunction(signature=(**request))]
fn chart_modern_single<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartModernSingleRequest {
        planets: bound_planets,
        houses: bound_houses,
        aspects_list: bound_aspects_list,
        seventh_house_degree_ut,
        planets_settings: bound_planets_settings,
        aspects_settings: bound_aspects_settings,
        show_zodiac_background_ring,
        show_motion_state,
        show_aspect_movement,
        gauquelin_sectors,
        gauquelin_cusps,
        glyph_size: bound_glyph_size,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "planets",
            "houses",
            "aspects_list",
            "seventh_house_degree_ut",
            "planets_settings",
            "aspects_settings",
            "show_zodiac_background_ring",
            "show_motion_state",
            "show_aspect_movement",
            "gauquelin_sectors",
            "gauquelin_cusps",
            "glyph_size",
        ],
        &[
            "planets",
            "houses",
            "aspects_list",
            "seventh_house_degree_ut",
            "planets_settings",
            "aspects_settings",
            "show_zodiac_background_ring",
            "show_motion_state",
            "show_aspect_movement",
            "gauquelin_sectors",
            "gauquelin_cusps",
            "glyph_size",
        ],
    )?;
    let planets = &bound_planets;
    let houses = &bound_houses;
    let aspects_list = &bound_aspects_list;
    let planets_settings = &bound_planets_settings;
    let aspects_settings = &bound_aspects_settings;
    let glyph_size = bound_glyph_size.as_str();
    let planets = points(planets)?;
    let houses = points(houses)?;
    let aspects: Vec<charts::ModernAspect> = extract_model(aspects_list)?;
    let settings: Vec<charts::ModernPointSetting> = extract_model(planets_settings)?;
    let aspect_settings: Vec<charts::ModernAspectSetting> = extract_model(aspects_settings)?;
    py.detach(|| {
        charts::draw_modern_single_parts(
            &planets.iter().collect::<Vec<_>>(),
            &houses.iter().collect::<Vec<_>>(),
            &aspects,
            charts::ModernWheelLayout {
                seventh: seventh_house_degree_ut,
                ring: show_zodiac_background_ring,
                motion: show_motion_state,
                movement: show_aspect_movement,
                glyph_size,
            },
            charts::ModernWheelSettings {
                points: &settings,
                aspects: &aspect_settings,
            },
            gauquelin_sectors,
            gauquelin_cusps.as_deref(),
        )
    })
    .map_err(|error| super::drawer_fields::render_error(py, error))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartModernDualRequest<'py> {
    planets_1: Bound<'py, PyAny>,
    houses_1: Bound<'py, PyAny>,
    planets_2: Bound<'py, PyAny>,
    aspects_list: Bound<'py, PyAny>,
    seventh_house_degree_ut: f64,
    planets_settings: Bound<'py, PyAny>,
    aspects_settings: Bound<'py, PyAny>,
    chart_type: pyo3::pybacked::PyBackedStr,
    show_zodiac_background_ring: bool,
    show_motion_state: bool,
    show_aspect_movement: bool,
    glyph_size: pyo3::pybacked::PyBackedStr,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_modern_dual<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartModernDualRequest {
        planets_1: bound_planets_1,
        houses_1: bound_houses_1,
        planets_2: bound_planets_2,
        aspects_list: bound_aspects_list,
        seventh_house_degree_ut,
        planets_settings: bound_planets_settings,
        aspects_settings: bound_aspects_settings,
        chart_type: bound_chart_type,
        show_zodiac_background_ring,
        show_motion_state,
        show_aspect_movement,
        glyph_size: bound_glyph_size,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "planets_1",
            "houses_1",
            "planets_2",
            "aspects_list",
            "seventh_house_degree_ut",
            "planets_settings",
            "aspects_settings",
            "chart_type",
            "show_zodiac_background_ring",
            "show_motion_state",
            "show_aspect_movement",
            "glyph_size",
        ],
        &[
            "planets_1",
            "houses_1",
            "planets_2",
            "aspects_list",
            "seventh_house_degree_ut",
            "planets_settings",
            "aspects_settings",
            "chart_type",
            "show_zodiac_background_ring",
            "show_motion_state",
            "show_aspect_movement",
            "glyph_size",
        ],
    )?;
    let planets_1 = &bound_planets_1;
    let houses_1 = &bound_houses_1;
    let planets_2 = &bound_planets_2;
    let aspects_list = &bound_aspects_list;
    let planets_settings = &bound_planets_settings;
    let aspects_settings = &bound_aspects_settings;
    let chart_type = bound_chart_type.as_str();
    let glyph_size = bound_glyph_size.as_str();
    let first = points(planets_1)?;
    let houses = points(houses_1)?;
    let second = points(planets_2)?;
    let aspects: Vec<charts::ModernAspect> = extract_model(aspects_list)?;
    let settings: Vec<charts::ModernPointSetting> = extract_model(planets_settings)?;
    let aspect_settings: Vec<charts::ModernAspectSetting> = extract_model(aspects_settings)?;
    py.detach(|| {
        charts::draw_modern_dual_parts(
            &first.iter().collect::<Vec<_>>(),
            &houses.iter().collect::<Vec<_>>(),
            &second.iter().collect::<Vec<_>>(),
            &aspects,
            charts::ModernWheelLayout {
                seventh: seventh_house_degree_ut,
                ring: show_zodiac_background_ring,
                motion: show_motion_state,
                movement: show_aspect_movement,
                glyph_size,
            },
            charts::ModernWheelSettings {
                points: &settings,
                aspects: &aspect_settings,
            },
            chart_type,
        )
    })
    .map_err(|error| super::drawer_fields::render_error(py, error))
}

/// Extract the actual public display mapping, preserving required-key errors.
fn classic_settings(value: &Bound<'_, PyAny>) -> PyResult<Vec<ClassicPointSetting>> {
    value
        .try_iter()?
        .map(|row| {
            let row = row?;
            // The collision label is required by the first consuming render stage.
            let label = row.get_item("label")?.extract()?;
            // Both mapping rows and public settings models expose optional fields via get.
            let glyph_id = row.call_method1("get", ("glyph_id",))?.extract()?;
            Ok(ClassicPointSetting {
                label,
                name: row.get_item("name")?.extract()?,
                color: row.get_item("color")?.extract()?,
                glyph_id,
            })
        })
        .collect()
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartDrawPlanetsRequest<'py> {
    radius: f64,
    available_kerykeion_celestial_points: Bound<'py, PyAny>,
    available_planets_setting: Bound<'py, PyAny>,
    third_circle_radius: f64,
    main_subject_first_house_degree_ut: f64,
    main_subject_seventh_house_degree_ut: f64,
    chart_type: pyo3::pybacked::PyBackedStr,
    second_subject_available_kerykeion_celestial_points: Option<Bound<'py, PyAny>>,
    second_subject_available_planets_setting: Option<Bound<'py, PyAny>>,
    external_view: bool,
    first_circle_radius: Option<f64>,
    second_circle_radius: Option<f64>,
    show_degree_indicators: bool,
    show_motion_state: bool,
}

#[pyfunction(signature=(**request))]
fn chart_draw_planets<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let ChartDrawPlanetsRequest {
        radius,
        available_kerykeion_celestial_points: bound_available_kerykeion_celestial_points,
        available_planets_setting: bound_available_planets_setting,
        third_circle_radius,
        main_subject_first_house_degree_ut,
        main_subject_seventh_house_degree_ut,
        chart_type: bound_chart_type,
        second_subject_available_kerykeion_celestial_points:
            bound_second_subject_available_kerykeion_celestial_points,
        second_subject_available_planets_setting: bound_second_subject_available_planets_setting,
        external_view,
        first_circle_radius,
        second_circle_radius,
        show_degree_indicators,
        show_motion_state,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "radius",
            "available_kerykeion_celestial_points",
            "available_planets_setting",
            "third_circle_radius",
            "main_subject_first_house_degree_ut",
            "main_subject_seventh_house_degree_ut",
            "chart_type",
            "second_subject_available_kerykeion_celestial_points",
            "second_subject_available_planets_setting",
            "external_view",
            "first_circle_radius",
            "second_circle_radius",
            "show_degree_indicators",
            "show_motion_state",
        ],
        &[
            "radius",
            "available_kerykeion_celestial_points",
            "available_planets_setting",
            "third_circle_radius",
            "main_subject_first_house_degree_ut",
            "main_subject_seventh_house_degree_ut",
            "chart_type",
            "second_subject_available_kerykeion_celestial_points",
            "second_subject_available_planets_setting",
            "external_view",
            "first_circle_radius",
            "second_circle_radius",
            "show_degree_indicators",
            "show_motion_state",
        ],
    )?;
    let available_kerykeion_celestial_points = &bound_available_kerykeion_celestial_points;
    let available_planets_setting = &bound_available_planets_setting;
    let chart_type = bound_chart_type.as_str();
    let second_subject_available_kerykeion_celestial_points =
        bound_second_subject_available_kerykeion_celestial_points.as_ref();
    let second_subject_available_planets_setting =
        bound_second_subject_available_planets_setting.as_ref();
    let kind = kerykeion_core::subjects::chart_data::ChartType::parse(chart_type)
        .map_err(|e| crate::convert::core_error(py, e))?;
    charts::validate_classic_secondary(
        kind,
        second_subject_available_kerykeion_celestial_points.is_some(),
    )
    .map_err(|e| super::drawer_fields::render_error(py, e))?;
    let first = points(available_kerykeion_celestial_points)?;
    let first_settings = classic_settings(available_planets_setting)?;
    let second = second_subject_available_kerykeion_celestial_points
        .map(points)
        .transpose()?;
    let second_settings: Option<Vec<ClassicPointSetting>> =
        second_subject_available_planets_setting
            .map(classic_settings)
            .transpose()?;
    let _ = (main_subject_first_house_degree_ut, second_circle_radius);
    let logger = ClassicLayoutLogger::capture(py)?;
    let diagnostic = |record: &charts::ClassicLayoutDiagnostic| logger.emit(record);
    py.detach(|| {
        let first_refs = first.iter().collect::<Vec<_>>();
        let second_refs = second.as_ref().map(|p| p.iter().collect::<Vec<_>>());
        let secondary = second_refs
            .as_deref()
            .map(|p| (p, second_settings.as_deref().unwrap_or(&first_settings)));
        charts::draw_supplied_planets_with_diagnostics(
            &first_refs,
            &first_settings,
            secondary,
            charts::ClassicPlanetLayout {
                radius,
                third: third_circle_radius,
                seventh: main_subject_seventh_house_degree_ut,
                kind,
                first_circle: first_circle_radius,
                external: external_view,
                show: show_degree_indicators,
                motion: show_motion_state,
            },
            logger.enabled().then_some(
                &diagnostic
                    as &(
                         dyn Fn(
                        &charts::ClassicLayoutDiagnostic,
                    ) -> Result<
                        (),
                        kerykeion_core::rendering::aspect_grids::AspectListError,
                    > + Sync
                     ),
            ),
        )
    })
    .map_err(|error| super::drawer_fields::render_error(py, error))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(chart_motion_marker, module)?)?;
    module.add_function(wrap_pyfunction!(chart_cluster_scale, module)?)?;
    module.add_function(wrap_pyfunction!(chart_cluster_rows, module)?)?;
    module.add_function(wrap_pyfunction!(chart_cluster_indicator, module)?)?;
    module.add_function(wrap_pyfunction!(chart_modern_single, module)?)?;
    module.add_function(wrap_pyfunction!(chart_modern_dual, module)?)?;
    module.add_function(wrap_pyfunction!(chart_draw_planets, module)?)
}
