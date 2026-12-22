//! Direct, typed calls to the native chart-data factory and SVG renderer.
//!
//! These private primitives have no public Python compatibility defaults.
//! Pydantic construction, strategy adapters and drawer mutation semantics are
//! separate facade responsibilities, not emulated with generic JSON dispatch.

#[cfg(doc)]
use super::errors::NativeCalculationError;
use super::errors::native_error;
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, OrbAdjustmentStrategy, PointOrbAdjustment,
};
use kerykeion_core::configuration::chart_settings::{
    ChartAspectSetting, default_celestial_points_settings, default_chart_aspects_settings,
    default_chart_colors,
};
use kerykeion_core::configuration::translations::ChartLanguage;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::chart_assets::ChartThemeName;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, DoubleChartAspectGridType, GlyphSize,
    SvgRenderOptions,
};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartDataOptions, ChartType, CompositeInfo, DistributionMethod,
    create_natal_chart_data,
};
use kerykeion_core::subjects::composite::{CompositeHouseAnchor, CompositeSubjectFactory};
use pyo3::prelude::*;

/// Transport checked aspect arithmetic as its original Python exception class.
/// No render retry or lossy conversion occurs at this typed boundary.
fn aspect_render_error(error: kerykeion_core::rendering::aspect_grids::AspectListError) -> PyErr {
    use kerykeion_core::rendering::aspect_grids::AspectListError;
    match error {
        AspectListError::ZeroDivision(message) => {
            pyo3::exceptions::PyZeroDivisionError::new_err(message)
        }
        AspectListError::Overflow(message) => pyo3::exceptions::PyOverflowError::new_err(message),
        AspectListError::Value(message) => pyo3::exceptions::PyValueError::new_err(message),
        AspectListError::Index(message) => pyo3::exceptions::PyIndexError::new_err(message),
        AspectListError::Application(error) => native_error(error, &[]),
        AspectListError::TemplateKey(key) => pyo3::exceptions::PyKeyError::new_err(key),
        AspectListError::TemplateInvalid { line, column } => {
            pyo3::exceptions::PyValueError::new_err(format!(
                "Invalid placeholder in string: line {line}, col {column}"
            ))
        }
    }
}
use pythonize::{depythonize, pythonize};
use std::collections::HashMap;

mod chart_helpers;
mod chart_utilities;

pub(crate) fn distribution_weights(
    weights: &Bound<'_, pyo3::types::PyMapping>,
    normalize_keys: bool,
) -> PyResult<HashMap<String, f64>> {
    weights
        .items()?
        .iter()
        .map(|item| {
            let (key, weight) = item.extract::<(String, f64)>()?;
            // Apply overrides in mapping order, including case-insensitive aliases.
            Ok((
                if normalize_keys {
                    key.to_lowercase()
                } else {
                    key
                },
                weight,
            ))
        })
        .collect()
}

mod chart_wheels;
mod drawer_fields;
mod ephemeris_notes;
mod metadata_parse;

/// Register retained-model drawer preparation primitives beside the renderer.
pub(super) fn register_drawer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    drawer_fields::register(module)?;
    ephemeris_notes::register(module)?;
    metadata_parse::register(module)?;
    chart_helpers::register(module)?;
    chart_wheels::register(module)?;
    chart_utilities::register(module)
}

/// Native natal chart-data over the supplied current model fields.
///
/// No extra subject-model validation or automatic repair occurs at this layer.
#[pyfunction]
#[pyo3(signature = (*, fields))]
pub(super) fn natal_chart_data<'py>(
    py: Python<'py>,
    fields: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let subject: Subject = depythonize(fields)?;
    let chart = create_natal_chart_data(&subject, &ChartDataOptions::with_defaults())
        .map_err(|e| native_error(e, &[]))?;
    match chart {
        ChartData::Single(single) => Ok(pythonize(py, &single)?),
        ChartData::Dual(_) => Err(native_error(
            KerykeionError::InternalError("natal factory returned dual chart data".into()),
            &[],
        )),
        ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => Err(native_error(
            KerykeionError::InternalError("natal factory returned return chart data".into()),
            &[],
        )),
    }
}

/// Render the supplied chart-data fields using native default drawing options.
///
/// Rendering resources are embedded by the core; no source checkout, local
/// template path, font installation or Python astronomy engine is consulted.
#[pyfunction]
#[pyo3(signature = (*, fields))]
pub(super) fn render_svg(fields: &Bound<'_, PyAny>) -> PyResult<String> {
    let kind: String = fields.get_item("chart_type")?.extract()?;
    ChartType::parse(&kind).map_err(|e| native_error(e, &[]))?;
    let chart = chart_document(fields)?;
    let drawer = ChartDrawer::new(&chart).map_err(|e| native_error(e, &[]))?;
    Ok(drawer.render().map_err(aspect_render_error)?.svg)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct RenderChartRequest<'py> {
    fields: Bound<'py, PyAny>,
    #[pyo3(default = String::from("full"))]
    variant: String,
    #[pyo3(default = Some(String::from("classic")))]
    theme: Option<String>,
    #[pyo3(default = String::from("list"))]
    double_chart_aspect_grid_type: String,
    #[pyo3(default = String::from("EN"))]
    chart_language: String,
    #[pyo3(default = None)]
    language_pack: Option<Bound<'py, PyAny>>,
    #[pyo3(default = false)]
    external_view: bool,
    #[pyo3(default = false)]
    transparent_background: bool,
    #[pyo3(default = None)]
    colors_settings: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    celestial_points_settings: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    aspects_settings: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    custom_title: Option<String>,
    #[pyo3(default = true)]
    show_house_position_comparison: bool,
    #[pyo3(default = false)]
    show_cusp_position_comparison: bool,
    #[pyo3(default = true)]
    auto_size: bool,
    #[pyo3(default = 20)]
    padding: i64,
    #[pyo3(default = true)]
    show_degree_indicators: bool,
    #[pyo3(default = true)]
    show_aspect_icons: bool,
    #[pyo3(default = String::from("modern"))]
    style: String,
    #[pyo3(default = true)]
    show_zodiac_background_ring: bool,
    #[pyo3(default = String::from("medium"))]
    glyph_size: String,
    #[pyo3(default = true)]
    show_diurnality: bool,
    #[pyo3(default = false)]
    show_motion_state: bool,
    #[pyo3(default = false)]
    show_out_of_bounds: bool,
    #[pyo3(default = false)]
    show_aspect_movement: bool,
    #[pyo3(default = false)]
    show_relationship_score: bool,
    #[pyo3(default = false)]
    show_ayanamsa_value: bool,
    #[pyo3(default = false)]
    show_polar_fallback_note: bool,
    #[pyo3(default = false)]
    minify: bool,
    #[pyo3(default = false)]
    remove_css_variables: bool,
    #[pyo3(default = None)]
    render_title: Option<String>,
    #[pyo3(default = None)]
    render_style: Option<pyo3::pybacked::PyBackedStr>,
    #[pyo3(default = None)]
    render_ring: Option<bool>,
    #[pyo3(default = None)]
    render_glyph_size: Option<pyo3::pybacked::PyBackedStr>,
    #[pyo3(default = None)]
    composite_first: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    composite_second: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    composite_is_diurnal: Option<bool>,
}

/// Native chart renderer with explicit drawer options and per-render overrides.
///
/// Purpose: back the public `ChartDrawer` facade (`generate_svg_string`,
/// wheel-only and aspect-grid-only variants) over the supplied current
/// chart-data model fields. Drawer construction reads every source
/// constructor option; the per-render arguments mirror the source
/// `generate_*` keyword overrides (`None` keeps the drawer default for
/// that render). A canonical `Composite` subject retains its two parents and
/// sect in the original model. The raw chart reader preserves that class in
/// [`kerykeion_core::subjects::chart_data::AnySubject`], without a dated wheel conversion.
///
/// Method and order: parse the chart document first (unknown `chart_type`
/// literals and malformed model maps fail before any option parsing). Optional
/// explicit parent parameters apply only to the legacy dated `Single` storage;
/// canonical models keep their own parents. Parse drawer options, then build
/// exactly one [`ChartDrawer`] via [`ChartDrawer::with_options`] and render the
/// requested variant. No retry or engine fallback occurs.
///
/// Units and domain: `padding` is pixels; `variant` is one of `"full"`,
/// `"wheel"` or `"grid"`. Subjects are current-model field maps;
/// `composite_is_diurnal` describes only the legacy explicit-parent parameters.
///
/// Errors: unknown chart types, drawer options, render styles, glyph sizes,
/// grid types, languages, themes and malformed settings use the existing
/// [`NativeCalculationError`] protocol. Selected optional-operand failures retain
/// their nominal `TypeError`/`AttributeError` and original diagnostic. Malformed
/// canonical parent fields retain their existing reader errors.
///
/// Limitations: this primitive renders strings rather than writing files and
/// performs no Pydantic model construction. The option-free `render_svg` entry
/// shares the same canonical chart reader, including retained composite parents.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(super) fn render_chart<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let RenderChartRequest {
        fields: bound_fields,
        variant: bound_variant,
        theme: bound_theme,
        double_chart_aspect_grid_type: bound_double_chart_aspect_grid_type,
        chart_language: bound_chart_language,
        language_pack: bound_language_pack,
        external_view,
        transparent_background,
        colors_settings: bound_colors_settings,
        celestial_points_settings: bound_celestial_points_settings,
        aspects_settings: bound_aspects_settings,
        custom_title,
        show_house_position_comparison,
        show_cusp_position_comparison,
        auto_size,
        padding,
        show_degree_indicators,
        show_aspect_icons,
        style: bound_style,
        show_zodiac_background_ring,
        glyph_size: bound_glyph_size,
        show_diurnality,
        show_motion_state,
        show_out_of_bounds,
        show_aspect_movement,
        show_relationship_score,
        show_ayanamsa_value,
        show_polar_fallback_note,
        minify,
        remove_css_variables,
        render_title,
        render_style: bound_render_style,
        render_ring,
        render_glyph_size: bound_render_glyph_size,
        composite_first: bound_composite_first,
        composite_second: bound_composite_second,
        composite_is_diurnal,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "fields",
            "variant",
            "theme",
            "double_chart_aspect_grid_type",
            "chart_language",
            "language_pack",
            "external_view",
            "transparent_background",
            "colors_settings",
            "celestial_points_settings",
            "aspects_settings",
            "custom_title",
            "show_house_position_comparison",
            "show_cusp_position_comparison",
            "auto_size",
            "padding",
            "show_degree_indicators",
            "show_aspect_icons",
            "style",
            "show_zodiac_background_ring",
            "glyph_size",
            "show_diurnality",
            "show_motion_state",
            "show_out_of_bounds",
            "show_aspect_movement",
            "show_relationship_score",
            "show_ayanamsa_value",
            "show_polar_fallback_note",
            "minify",
            "remove_css_variables",
            "render_title",
            "render_style",
            "render_ring",
            "render_glyph_size",
            "composite_first",
            "composite_second",
            "composite_is_diurnal",
        ],
        &["fields"],
    )?;
    let fields = &bound_fields;
    let variant = bound_variant.as_str();
    let theme = bound_theme.as_deref();
    let double_chart_aspect_grid_type = bound_double_chart_aspect_grid_type.as_str();
    let chart_language = bound_chart_language.as_str();
    let language_pack = bound_language_pack.as_ref();
    let colors_settings = bound_colors_settings.as_ref();
    let celestial_points_settings = bound_celestial_points_settings.as_ref();
    let aspects_settings = bound_aspects_settings.as_ref();
    let style = bound_style.as_str();
    let glyph_size = bound_glyph_size.as_str();
    let render_style = bound_render_style.as_deref();
    let render_glyph_size = bound_render_glyph_size.as_deref();
    let composite_first = bound_composite_first.as_ref();
    let composite_second = bound_composite_second.as_ref();
    use kerykeion_core::configuration::chart_settings::CelestialPointSetting;

    let kind: String = fields
        .get_item("chart_type")
        .map_err(|e| {
            native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "chart fields must carry chart_type: {e}"
                )),
                &[],
            )
        })?
        .extract()
        .map_err(|_| {
            native_error(
                KerykeionError::InvalidConfiguration(
                    "chart fields must carry chart_type".to_owned(),
                ),
                &[],
            )
        })?;
    let kind = ChartType::parse(&kind).map_err(|e| native_error(e, &[]))?;
    let mut chart = chart_document(fields)?;
    // Only legacy dated Single storage can need explicit parent provenance.
    // Canonical Composite owners already retain their actual parents and sect;
    // these optional parameters must not replace that stored canonical data.
    if kind == ChartType::Composite
        && let ChartData::Single(single) = &mut chart
        && single.composite_info.is_none()
        && let (Some(first), Some(second)) = (composite_first, composite_second)
    {
        let first_subject: Subject = depythonize(first)?;
        let second_subject: Subject = depythonize(second)?;
        single.composite_info = Some(Box::new(CompositeInfo {
            first_subject,
            second_subject,
            is_diurnal: composite_is_diurnal,
        }));
    }

    let parsed_theme: Option<ChartThemeName> = theme
        .map(ChartThemeName::parse)
        .transpose()
        .map_err(|e| native_error(e, &[]))?;
    let grid_type = DoubleChartAspectGridType::parse(double_chart_aspect_grid_type)
        .map_err(|e| native_error(e, &[]))?;
    let pack: Option<serde_json::Value> =
        language_pack.map(depythonize).transpose().map_err(|e| {
            native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "language_pack must be a mapping: {e}"
                )),
                &[],
            )
        })?;
    let (language, custom_language_code) = match ChartLanguage::from_code(chart_language) {
        Some(language) => (language, None),
        None if pack.is_some() => (ChartLanguage::En, Some(chart_language.to_owned())),
        None => {
            return Err(native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "chart_language {chart_language:?} is not available"
                )),
                &[],
            ));
        }
    };
    let colors: std::collections::HashMap<String, String> = match colors_settings {
        Some(table) => depythonize(table)?,
        None => default_chart_colors(),
    };
    let points: Vec<CelestialPointSetting> = match celestial_points_settings {
        Some(table) => depythonize(table)?,
        None => default_celestial_points_settings(),
    };
    let aspects: Vec<ChartAspectSetting> = match aspects_settings {
        Some(table) => depythonize(table)?,
        None => default_chart_aspects_settings(),
    };
    let parsed_style = ChartStyle::parse(style).map_err(|e| native_error(e, &[]))?;
    let parsed_glyph = GlyphSize::parse(glyph_size).map_err(|e| native_error(e, &[]))?;

    let options = ChartDrawerOptions {
        theme: parsed_theme,
        style: parsed_style,
        double_chart_aspect_grid_type: grid_type,
        external_view,
        transparent_background,
        show_degree_indicators,
        show_aspect_icons,
        show_motion_state,
        show_aspect_movement,
        show_zodiac_background_ring,
        glyph_size: parsed_glyph,
        show_out_of_bounds,
        show_house_position_comparison,
        show_cusp_position_comparison,
        show_diurnality,
        show_relationship_score,
        show_polar_fallback_note,
        show_ephemeris_notes: false,
        ephemeris_note_labels: Default::default(),
        show_ayanamsa_value,
        custom_title,
        auto_size,
        padding,
        chart_language: language,
        custom_language_code,
        language_pack: pack,
        colors_settings: colors,
        celestial_points_settings: points,
        aspects_settings: aspects,
    };
    let drawer = ChartDrawer::with_options(&chart, options).map_err(|e| native_error(e, &[]))?;

    let render_options = SvgRenderOptions {
        minify,
        remove_css_variables,
        custom_title: render_title,
        style: render_style
            .map(ChartStyle::parse)
            .transpose()
            .map_err(|e| native_error(e, &[]))?,
        show_zodiac_background_ring: render_ring,
        glyph_size: render_glyph_size
            .map(GlyphSize::parse)
            .transpose()
            .map_err(|e| native_error(e, &[]))?,
    };
    let rendered = match variant {
        "full" => drawer
            .render_with_options(&render_options)
            .map_err(aspect_render_error)?,
        "wheel" => drawer
            .render_wheel_with_options(&render_options)
            .map_err(aspect_render_error)?,
        "grid" => drawer
            .render_aspect_grid_with_options(&render_options)
            .map_err(aspect_render_error)?,
        other => {
            return Err(native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "unknown chart render variant {other:?}; expected 'full', 'wheel' or 'grid'"
                )),
                &[],
            ));
        }
    };
    Ok(rendered.svg)
}

/// Parse one per-point orb-adjustment table from Python facade values.
///
/// Purpose: project the source `Mapping[str, float | Mapping[str, float]]`
/// table into native [`PointOrbAdjustment`] values without inheriting the
/// facade's spelling. `None` (no table) is handled by the caller and keeps
/// the per-chart-type default; an explicit empty table disables luminary
/// widening, exactly like the source.
///
/// Method and order: each value is tried as a scalar degree delta first,
/// then as a per-aspect mapping (`"*"` is the default for unlisted aspects).
/// Anything else fails as [`NativeCalculationError`] before any aspects run.
///
/// Units and domain: deltas are degrees; keys are source-spelled point and
/// aspect names. Non-finite deltas are rejected by the aspects engine.
///
/// Errors: non-numeric/non-mapping values fail as invalid configuration;
/// unknown point names are validated by the aspects engine.
fn parse_point_orb_adjustments(
    table: &Bound<'_, PyAny>,
) -> PyResult<HashMap<String, PointOrbAdjustment>> {
    use pyo3::types::PyDict;
    let dict = table.cast::<PyDict>().map_err(|_| {
        native_error(
            KerykeionError::InvalidConfiguration(
                "point_orb_adjustments must be a mapping of point name to degree delta or aspect mapping".into(),
            ),
            &[],
        )
    })?;
    let mut out = HashMap::with_capacity(dict.len());
    for (key, value) in dict {
        let point: String = key.extract().map_err(|_| {
            native_error(
                KerykeionError::InvalidConfiguration(
                    "point_orb_adjustments keys must be point names".into(),
                ),
                &[],
            )
        })?;
        if let Ok(delta) = value.extract::<f64>() {
            out.insert(point, PointOrbAdjustment::Scalar(delta));
        } else if let Ok(per_aspect) = value.extract::<HashMap<String, f64>>() {
            out.insert(point, PointOrbAdjustment::PerAspect(per_aspect));
        } else {
            return Err(native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "point_orb_adjustments[{point:?}] must be a degree delta or a mapping of aspect name to delta"
                )),
                &[],
            ));
        }
    }
    Ok(out)
}

/// Native midpoint composite over two supplied current model fields.
///
/// Purpose: back the public `CompositeSubjectFactory`
/// (`get_midpoint_composite_subject_model`) over the supplied current
/// natal-subject field maps. Validates the house anchor (anything but the
/// three source spellings is refused, never silently `"auto"`), builds the
/// native [`CompositeSubjectFactory`] over the two parents and runs the
/// midpoint path, then projects the composite document to plain Python
/// values for canonical `CompositeSubjectModel` construction.
///
/// Method and order: parse the anchor first, convert both parents, build
/// the factory (incompatible settings and empty common-point intersections
/// fail here), then run exactly one native midpoint call. No retry, no
/// engine fallback; midpoint math needs no ephemeris.
///
/// Units and domain: positions are degrees; the anchor is one of `"auto"`,
/// `"ascendant"` or `"midheaven"`. Subjects are current-model field maps.
///
/// Errors: unknown anchors, incompatible parents and backend failures fail
/// as [`NativeCalculationError`]; the public facade pre-validates the
/// source-exact messages.
///
/// Limitations: the Davison recast path stays open; this binding performs
/// no Pydantic validation.
#[pyfunction]
#[pyo3(signature = (*, first, second, chart_name = None, house_anchor = "auto"))]
pub(super) fn composite_midpoint<'py>(
    py: Python<'py>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    chart_name: Option<&str>,
    house_anchor: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let anchor = CompositeHouseAnchor::parse(house_anchor).map_err(|e| native_error(e, &[]))?;
    let first_subject: Subject = depythonize(first)?;
    let second_subject: Subject = depythonize(second)?;
    let factory = CompositeSubjectFactory::new(&first_subject, &second_subject, chart_name, anchor)
        .map_err(|e| native_error(e, &[]))?;
    let composite = factory.midpoint().map_err(|e| native_error(e, &[]))?;
    Ok(pythonize(py, &composite)?)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ChartDataRequest<'py> {
    chart_type: pyo3::pybacked::PyBackedStr,
    first: Bound<'py, PyAny>,
    #[pyo3(default = None)]
    second: Option<Bound<'py, PyAny>>,
    #[pyo3(default = None)]
    active_points: Option<Vec<String>>,
    #[pyo3(default = None)]
    active_aspects: Option<Bound<'py, PyAny>>,
    #[pyo3(default = true)]
    include_house_comparison: bool,
    #[pyo3(default = false)]
    include_relationship_score: bool,
    #[pyo3(default = None)]
    axis_orb_limit: Option<f64>,
    #[pyo3(default = None)]
    point_orb_adjustments: Option<Bound<'py, PyAny>>,
    #[pyo3(default = String::from("max_explicit"))]
    point_orb_adjustment_strategy: String,
    #[pyo3(default = String::from("weighted"))]
    distribution_method: String,
    #[pyo3(default = None)]
    custom_distribution_weights: Option<HashMap<String, f64>>,
}

/// Native chart-data dispatch with explicit analysis options.
///
/// Parses kind/options, then reads each supplied canonical subject through the
/// shared raw-model owner and executes exactly one native factory policy. The
/// actual dated/composite/return class and optional metadata stay in that owner;
/// no wheel projection, inferred date/place or astronomical retry occurs.
/// Aspect limits/orbs are degrees and distribution weights are unit-free.
///
/// Unknown types, missing required second subjects, invalid options, malformed
/// model fields and ordered-validator failures return NativeCalculationError.
/// Public facades remain responsible for live Python object protocols.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(super) fn chart_data<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let ChartDataRequest {
        chart_type: bound_chart_type,
        first: bound_first,
        second: bound_second,
        active_points,
        active_aspects: bound_active_aspects,
        include_house_comparison,
        include_relationship_score,
        axis_orb_limit,
        point_orb_adjustments: bound_point_orb_adjustments,
        point_orb_adjustment_strategy: bound_point_orb_adjustment_strategy,
        distribution_method: bound_distribution_method,
        custom_distribution_weights,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "chart_type",
            "first",
            "second",
            "active_points",
            "active_aspects",
            "include_house_comparison",
            "include_relationship_score",
            "axis_orb_limit",
            "point_orb_adjustments",
            "point_orb_adjustment_strategy",
            "distribution_method",
            "custom_distribution_weights",
        ],
        &["chart_type", "first"],
    )?;
    let chart_type = bound_chart_type.as_str();
    let first = &bound_first;
    let second = bound_second.as_ref();
    let active_aspects = bound_active_aspects.as_ref();
    let point_orb_adjustments = bound_point_orb_adjustments.as_ref();
    let point_orb_adjustment_strategy = bound_point_orb_adjustment_strategy.as_str();
    let distribution_method = bound_distribution_method.as_str();
    let kind = ChartType::parse(chart_type).map_err(|e| native_error(e, &[]))?;
    let aspects: Option<Vec<ActiveAspectConfig>> = active_aspects.map(depythonize).transpose()?;
    if let Some(limit) = axis_orb_limit
        && !limit.is_finite()
    {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "axis_orb_limit must be a finite number of degrees".into(),
            ),
            &[],
        ));
    }
    let adjustments = point_orb_adjustments
        .map(parse_point_orb_adjustments)
        .transpose()?;
    let orb_strategy = OrbAdjustmentStrategy::parse(point_orb_adjustment_strategy)
        .map_err(|e| native_error(e, &[]))?;
    let distributions =
        DistributionMethod::parse(distribution_method).map_err(|e| native_error(e, &[]))?;
    let options = ChartDataOptions {
        score_version: kerykeion_core::analysis::relationship::ScoreVersion::default(),
        active_points,
        active_aspects: aspects,
        axis_orb_limit,
        point_orb_adjustments: adjustments,
        orb_strategy,
        distribution_method: distributions,
        custom_weights: custom_distribution_weights,
        include_house_comparison,
        include_relationship_score,
    };
    let first_subject = analysis_subject(first, true)?;
    let second_subject = second
        .map(|value| analysis_subject(value, false))
        .transpose()?;
    let chart = kerykeion_core::subjects::chart_data::create_chart_data_with_models(
        kind,
        first_subject.as_ref(),
        second_subject
            .as_ref()
            .map(kerykeion_core::subjects::chart_data::AnySubject::as_ref),
        &options,
    )
    .map_err(|e| native_error(e, &[]))?;
    // Project the inner document (which carries `chart_type`), not the
    // Rust enum envelope, so the facade receives one flat model map.
    match chart {
        ChartData::Single(single) => Ok(pythonize(py, &single)?),
        ChartData::Dual(dual) => Ok(pythonize(py, &dual)?),
        ChartData::CanonicalSingle(single) => Ok(pythonize(py, &single.source_fields())?),
        ChartData::CanonicalDual(dual) => Ok(pythonize(py, &dual.source_fields())?),
    }
}

/// Read the actual canonical class through the shared raw model owner.
/// Existing scalar/validator errors propagate without a dated wheel or snapshot.
fn analysis_subject(
    fields: &Bound<'_, PyAny>,
    allow_composite: bool,
) -> PyResult<kerykeion_core::subjects::chart_data::AnySubject> {
    let document: serde_json::Value = depythonize(fields)?;
    kerykeion_core::subjects::chart_data::AnySubject::from_model_document(
        &document,
        allow_composite,
    )
    .map_err(|error| native_error(error, &[]))
}

/// Read supplied chart analyses and actual subject classes without recomputing.
/// The core's original generic declarations and canonical child readers own all
/// defaults, scalar admission and validation; complete payloads remain boxed.
pub(crate) fn chart_document(fields: &Bound<'_, PyAny>) -> PyResult<ChartData> {
    let document: serde_json::Value = depythonize(fields)?;
    kerykeion_core::subjects::chart_data::chart_data_from_model_document(&document)
        .map_err(|error| native_error(error, &[]))
}

/// Native real-component civil calendar conversion, retaining fractional fields.
///
/// Inputs are astronomical years, months, days and decimal hours. Validate the
/// calendar name, then delegate once to the checked core floor kernel; output
/// is Julian days with no owner, ephemeris, timezone or clock acquisition.
/// Invalid names/nonfinite inputs/results raise NativeCalculationError.
/// Source-specific operand protocols are admitted by the facade. Full extreme
/// floating domains are not certified by this bounded calendar transport.
#[pyfunction]
#[pyo3(signature = (*, year, month, day, hour, calendar))]
pub(super) fn julday_real(
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    calendar: &str,
) -> PyResult<f64> {
    kerykeion_core::backend::calendar::julday_real(year, month, day, hour, calendar)
        .map_err(|error| native_error(error, &[]))
}

/// Shared exact-binary decimal rounding for bounded compatibility probes.
#[pyfunction]
#[pyo3(signature = (*, value, decimals))]
pub(super) fn round_half_even(value: f64, decimals: usize) -> f64 {
    kerykeion_core::foundation::numbers::round_half_even(value, decimals)
}

/// Native Julian Day in either source calendar.
///
/// Purpose: back the shared-boundary `ephe.julday` the byte-identical
/// utilities facade calls (`civil_jd`): convert civil components to a
/// Julian Day with the Julian or Gregorian calendar algorithm, so
/// pure-Python techniques (firdaria timelines) and calendar helpers share
/// the engine's day count without a second implementation. The facade owns
/// calendar selection and component validation; this binding only evaluates
/// the day count.
///
/// Method and order: reject non-finite hours and out-of-range months first,
/// then evaluate the named calendar branch. Out-of-range days roll over
/// linearly (February 29 of a common year reads as March 1), matching the
/// backend normalization the callers rely on. No retry, no engine fallback;
/// calendar math needs no ephemeris.
///
/// Units and domain: `year` uses astronomical numbering (0 = 1 BCE);
/// `month` is 1–12; `day` is the civil day; `hour` is a decimal-hour
/// fraction; `calendar` is one of `"gregorian"` or `"julian"`. Returns the
/// Julian Day (UT day count).
///
/// Errors: non-finite hours, out-of-range months and unknown calendars fail
/// as [`NativeCalculationError`]; the public facade pre-validates the
/// source-exact messages.
///
/// Limitations: the Gregorian century correction applies exactly as ported;
/// dates outside the supported arithmetic domain are not specially guarded.
#[pyfunction]
#[pyo3(signature = (*, year, month, day, hour, calendar = "gregorian"))]
pub(super) fn julday(year: i32, month: u8, day: u8, hour: f64, calendar: &str) -> PyResult<f64> {
    kerykeion_core::backend::calendar::julday(year, month, day, hour, calendar)
        .map_err(|error| native_error(error, &[]))
}

/// Native Julian-Day decomposition in either source calendar.
///
/// Purpose: back the Davison recast (`jd_to_ymd_hms`): decompose a Julian
/// Day with the Fliegel–Van Flandern inverses for the Julian and
/// Gregorian calendars so the Python facade can select the
/// calendar, round to the nearest second and carry midnight exactly like
/// the pinned source. The facade owns calendar selection, rounding and
/// boundary clamps; this binding only inverts the day count.
///
/// Method and order: reject non-finite days first (the facade only ever
/// passes the mean of two finite subject days), then invert in the named
/// calendar. No retry, no engine fallback; calendar math needs no ephemeris.
///
/// Units and domain: `jd` is a Julian Day (UT); `calendar` is one of
/// `"gregorian"` or `"julian"`. Returns `(year, month, day, hour_frac)`
/// with astronomical year numbering (0 = 1 BCE).
///
/// Errors: non-finite days and unknown calendars fail as
/// [`NativeCalculationError`]; the public facade pre-validates the
/// source-exact messages.
///
/// Limitations: second-rounding and the 1 BCE/1 CE boundary clamps stay in
/// the Python facade over these raw fields; this binding performs no
/// Pydantic validation.
#[pyfunction]
#[pyo3(signature = (*, jd, calendar = "gregorian"))]
pub(super) fn revjul(jd: f64, calendar: &str) -> PyResult<(i32, u8, u8, f64)> {
    kerykeion_core::backend::calendar::revjul(jd, calendar)
        .map_err(|error| native_error(error, &[]))
}

pub(crate) mod factory;
