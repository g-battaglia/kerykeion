//! Typed drawer boundaries and the documented renderer callback adapter.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use kerykeion_core::configuration::chart_settings::{CelestialPointSetting, ChartAspectSetting};
use kerykeion_core::configuration::translations::ChartLanguage;
use kerykeion_core::rendering::chart_assets::ChartThemeName;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, DoubleChartAspectGridType, GlyphSize,
    RendererError, SvgRenderOptions, SvgVariant, TemplateRenderer, TemplateValue, VerticalOffsets,
};
use kerykeion_core::rendering::info_rows::SiderealNameRowPrefix;
use kerykeion_core::subjects::chart_data::{ChartData, ChartType, DualChartData, SingleChartData};
use pyo3::exceptions::{PyNotImplementedError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyMapping, PyTuple};
use pythonize::{depythonize, pythonize};
use serde::de::DeserializeOwned;

use super::aspect_render_error;
use crate::convert::extract_model;
use crate::convert::models::extract_model_as;
use crate::convert::{core_error, validate_model};
use kerykeion_core::foundation::utilities::python_repr_str;

mod info;

#[pyclass(frozen)]
struct DrawerUnset;

/// Rendering ownership: Core handles built-ins; only extensions retain Python state.
pub(super) enum RendererSelection {
    /// Initial or cleared drawer; no renderer is available yet.
    Pending,
    /// Core renders the built-in sections without a Python renderer object.
    Builtin,
    /// Strong owner of a selected public renderer extension.
    Custom(Py<PyAny>),
}

/// Renderer captured for one render after initialization/clear admission.
/// Unlike stored lifecycle state, this owned view cannot represent Pending.
/// A custom renderer keeps the same strong reference until the call completes.
pub(super) enum ReadyRenderer {
    /// Captured built-in selection; no Python renderer is retained.
    Builtin,
    /// Strong reference to the initialized documented extension.
    Custom(Py<PyAny>),
}

/// Convert the fixed private delegate vocabulary to Core's existing output type.
/// Public methods supply these three spellings; unsupported low-level calls
/// are rejected at the binding boundary instead of reaching an invariant panic.
fn svg_variant(name: &str) -> Option<SvgVariant> {
    match name {
        "full" => Some(SvgVariant::Full),
        "wheel" => Some(SvgVariant::Wheel),
        "grid" => Some(SvgVariant::AspectGrid),
        _ => None,
    }
}

/// Rust configuration; canonical mutable models remain on the public drawer.
#[pyclass(module = "kerykeion._native")]
struct DrawerState {
    options: Option<ChartDrawerOptions>,
    renderer: RendererSelection,
    initial_theme: Option<ChartThemeName>,
    warned: HashSet<&'static str>,
    prepared_sections: Option<PreparedRendererSections>,
}

#[pymethods]
impl DrawerState {
    #[pyo3(signature = (*, renderer))]
    fn select_renderer(&mut self, renderer: Option<Py<PyAny>>) {
        if renderer.is_some()
            && let Some(options) = &mut self.options
        {
            options.theme = self.initial_theme;
        }
        self.renderer = match renderer {
            Some(renderer) => RendererSelection::Custom(renderer),
            None => RendererSelection::Builtin,
        };
    }

    fn __traverse__(&self, visit: pyo3::gc::PyVisit<'_>) -> Result<(), pyo3::gc::PyTraverseError> {
        match &self.renderer {
            RendererSelection::Custom(renderer) => visit.call(renderer),
            RendererSelection::Pending | RendererSelection::Builtin => Ok(()),
        }
    }

    fn __clear__(&mut self) {
        self.renderer = RendererSelection::Pending;
    }
}

pub(super) fn render_error(
    py: Python<'_>,
    error: kerykeion_core::rendering::aspect_grids::AspectListError,
) -> PyErr {
    match error {
        kerykeion_core::rendering::aspect_grids::AspectListError::Application(error) => {
            core_error(py, error)
        }
        error => aspect_render_error(error),
    }
}

fn application_error(py: Python<'_>, message: String) -> PyErr {
    match py
        .import("kerykeion.schemas.exceptions")
        .and_then(|module| module.getattr("KerykeionException"))
        .and_then(|class| class.call1((message,)))
    {
        Ok(value) => PyErr::from_value(value),
        Err(error) => error,
    }
}

fn option<'py>(values: &Bound<'py, PyDict>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    values
        .get_item(name)?
        .ok_or_else(|| PyValueError::new_err(format!("missing drawer option {name}")))
}

fn parse_style(value: &str, py: Python<'_>) -> PyResult<ChartStyle> {
    ChartStyle::parse(value).map_err(|_| {
        application_error(
            py,
            format!(
                "Style {} is not available. Allowed values: classic, modern.",
                python_repr_str(value)
            ),
        )
    })
}

fn parse_glyph(value: &str, py: Python<'_>) -> PyResult<GlyphSize> {
    GlyphSize::parse(value).map_err(|_| {
        application_error(
            py,
            format!(
                "Glyph size {} is not available. Allowed values: small, medium, large.",
                python_repr_str(value)
            ),
        )
    })
}

fn style_value(value: &Bound<'_, PyAny>) -> PyResult<ChartStyle> {
    if value.is_none() {
        return Err(application_error(
            value.py(),
            "Style None is not available. Allowed values: classic, modern.".to_owned(),
        ));
    }
    parse_style(&value.extract::<String>()?, value.py())
}

fn glyph_value(value: &Bound<'_, PyAny>) -> PyResult<GlyphSize> {
    if value.is_none() {
        return Err(application_error(
            value.py(),
            "Glyph size None is not available. Allowed values: small, medium, large.".to_owned(),
        ));
    }
    parse_glyph(&value.extract::<String>()?, value.py())
}

/// Installed labels already accepted by one exact public model declaration.
struct InstalledLabels {
    /// The class, its validator and its constructor at the time of validation.
    declaration: [Py<PyAny>; 3],
    /// Validated native labels, bounded by the installed languages.
    languages: HashMap<ChartLanguage, serde_json::Value>,
}

/// Immutable installed labels; caller packs are never retained.
static INSTALLED_LABELS: Mutex<Option<InstalledLabels>> = Mutex::new(None);

/// Return the validated labels of one installed language.
///
/// Both the labels and the model are fixed, so their validation is repeated
/// only if the model, its validator or its constructor has been replaced. A
/// class that is not the installed one may return other labels at each call.
fn installed_language(
    py: Python<'_>,
    model: &Bound<'_, PyAny>,
    language: ChartLanguage,
) -> PyResult<serde_json::Value> {
    let calculate = || -> PyResult<serde_json::Value> {
        let fields = crate::settings_bridge::builtin_language(py, language)?;
        extract_model(&model.call((), Some(&fields))?)
    };
    if !crate::convert::models::is_installed_model(
        model,
        "kerykeion.schemas.settings_models",
        "KerykeionLanguageModel",
    )? {
        return calculate();
    }
    let declaration = [
        model.clone(),
        model.getattr(pyo3::intern!(py, "__pydantic_validator__"))?,
        model.getattr(pyo3::intern!(py, "__init__"))?,
    ];
    let current = |labels: &InstalledLabels| {
        labels
            .declaration
            .iter()
            .zip(&declaration)
            .all(|(known, actual)| known.bind(py).is(actual))
    };
    // The lock is never held while Python code runs or an object is released.
    if let Some(labels) = INSTALLED_LABELS
        .lock()
        .expect("installed chart labels")
        .as_ref()
        .filter(|labels| current(labels))
        .and_then(|labels| labels.languages.get(&language))
    {
        return Ok(labels.clone());
    }
    let labels = calculate()?;
    let mut installed = INSTALLED_LABELS.lock().expect("installed chart labels");
    let replaced = if installed.as_ref().is_some_and(current) {
        None
    } else {
        installed.replace(InstalledLabels {
            declaration: declaration.map(Bound::unbind),
            languages: HashMap::new(),
        })
    };
    if let Some(installed) = installed.as_mut() {
        installed.languages.insert(language, labels.clone());
    }
    drop(installed);
    drop(replaced);
    Ok(labels)
}

/// Validate the installed labels and explicit overrides with the public model.
fn validated_language(
    py: Python<'_>,
    language: &str,
    overrides: Option<serde_json::Value>,
) -> PyResult<serde_json::Value> {
    let selected = ChartLanguage::from_code(language);
    let fallback = selected.unwrap_or(ChartLanguage::En);
    let model = |py| {
        PyModule::import(py, "kerykeion.schemas.settings_models")?.getattr("KerykeionLanguageModel")
    };
    let fields = match overrides {
        Some(serde_json::Value::Object(overrides))
            if selected.is_none() && !overrides.is_empty() =>
        {
            pythonize(py, &overrides)?.cast_into::<PyDict>()?
        }
        Some(overrides) => {
            let base = crate::settings_bridge::builtin_language(py, fallback)?;
            let merged = kerykeion_core::configuration::translations::deep_merge(
                &depythonize(base.as_any())?,
                &overrides,
            );
            pythonize(py, &merged)?.cast_into::<PyDict>()?
        }
        None => return installed_language(py, &model(py)?, fallback),
    };
    extract_model(&model(py)?.call((), Some(&fields))?)
}

/// Typed rendering options and the public rows that retain caller metadata.
struct DrawerSettings<'py> {
    /// Only declared rendering fields cross into Core.
    options: ChartDrawerOptions,
    /// Mutable point dictionaries, including any caller-defined fields.
    point_settings: Bound<'py, PyList>,
    /// Mutable aspect dictionaries, separate from the caller's containers.
    aspect_settings: Bound<'py, PyList>,
}

/// Copy mapping rows without requiring paint or template fields at construction.
/// Keep nested user values shared and normalize typed rows to dictionaries.
fn setting_rows<'py, T>(values: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>>
where
    T: DeserializeOwned + serde::Serialize,
{
    let py = values.py();
    let rows = PyList::empty(py);
    for original in values.try_iter()? {
        let original = original?;
        let row = if let Ok(dictionary) = original.cast::<PyDict>() {
            dictionary.copy()?
        } else if let Ok(mapping) = original.cast::<PyMapping>() {
            let dictionary = PyDict::new(py);
            dictionary.update(mapping)?;
            dictionary
        } else {
            pythonize(py, &depythonize::<T>(&original)?)?.cast_into::<PyDict>()?
        };
        rows.append(row)?;
    }
    Ok(rows)
}

/// Project only the names used for layout and dynamic point selection.
/// These transient entries never supply paint, weights or IDs to a render.
fn layout_points(rows: &Bound<'_, PyList>) -> PyResult<Vec<CelestialPointSetting>> {
    rows.iter()
        .map(|row| {
            let name: String = row.get_item("name")?.extract()?;
            Ok(CelestialPointSetting::new(0, &name, "", 0, ""))
        })
        .collect()
}

/// Match each occurrence in Core's activation order to the drawer's own row.
/// All views share the same shallow copy, including rows with duplicate names.
fn active_rows<'py>(
    rows: &Bound<'py, PyList>,
    points: &[CelestialPointSetting],
    selected: &[CelestialPointSetting],
) -> PyResult<Bound<'py, PyList>> {
    let mut indices = HashMap::<&str, VecDeque<usize>>::new();
    for (index, point) in points.iter().enumerate() {
        indices.entry(&point.name).or_default().push_back(index);
    }
    let values = PyList::empty(rows.py());
    for point in selected {
        let index = indices
            .get_mut(point.name.as_str())
            .and_then(VecDeque::pop_front)
            .ok_or_else(|| PyValueError::new_err(format!("Missing setting for {}", point.name)))?;
        values.append(rows.get_item(index)?)?;
    }
    Ok(values)
}

/// Preserve the public missing-key error for incomplete dictionaries while
/// keeping typed conversion errors for invalid values in complete rows.
fn render_rows<T: DeserializeOwned>(rows: &Bound<'_, PyAny>, keys: &[&str]) -> PyResult<Vec<T>> {
    match depythonize(rows) {
        Ok(values) => Ok(values),
        Err(error) => {
            if let Ok(list) = rows.cast::<PyList>() {
                for row in list.iter() {
                    if let Ok(dictionary) = row.cast::<PyDict>() {
                        for key in keys {
                            if !dictionary.contains(*key)? {
                                return Err(pyo3::exceptions::PyKeyError::new_err(
                                    (*key).to_owned(),
                                ));
                            }
                        }
                    }
                }
            }
            Err(error.into())
        }
    }
}

/// Validate constructor options and capture the drawer's mutable settings.
fn options<'py>(values: &Bound<'py, PyDict>) -> PyResult<DrawerSettings<'py>> {
    let py = values.py();
    let language: String = option(values, "chart_language")?.extract()?;
    let pack = option(values, "language_pack")?;
    let mut pack: Option<serde_json::Value> = if pack.is_none() {
        None
    } else {
        Some(depythonize(&pack)?)
    };
    let (chart_language, custom_language_code) = match ChartLanguage::from_code(&language) {
        Some(language) => (language, None),
        None if pack.is_some() => (ChartLanguage::En, Some(language.clone())),
        None => {
            return Err(application_error(py, format!(
                "chart_language {language:?} is not available. Valid languages: EN, FR, PT, IT, CN, ES, RU, TR, DE, HI — or supply a language_pack to introduce a custom language."
            ).replace('"', "'")));
        }
    };
    let ephemeris_note_labels = ChartDrawerOptions::capture_ephemeris_note_labels(pack.as_ref())
        .map_err(|error| core_error(py, error))?;
    pack = Some(validated_language(py, &language, pack.take())?);
    let grid: String = option(values, "double_chart_aspect_grid_type")?.extract()?;
    let grid_type = DoubleChartAspectGridType::parse(&grid).map_err(|_| {
        application_error(
            py,
            format!("double_chart_aspect_grid_type {grid:?} is not valid. Use 'list' or 'table'.")
                .replace('"', "'"),
        )
    })?;
    let style = style_value(&option(values, "style")?)?;
    let glyph_size = glyph_value(&option(values, "glyph_size")?)?;
    let theme: Option<String> = option(values, "theme")?.extract()?;
    let theme = theme
        .as_deref()
        .map(|name| {
            ChartThemeName::parse(name).map_err(|_| {
                application_error(
                    py,
                    format!("Theme {name} is not available. Set None for default theme."),
                )
            })
        })
        .transpose()?;
    let point_settings =
        setting_rows::<CelestialPointSetting>(&option(values, "celestial_points_settings")?)?;
    let aspect_settings = setting_rows::<ChartAspectSetting>(&option(values, "aspects_settings")?)?;
    let colors: HashMap<String, String> = depythonize(&option(values, "colors_settings")?)?;
    let options = ChartDrawerOptions {
        theme,
        style,
        double_chart_aspect_grid_type: grid_type,
        chart_language,
        custom_language_code,
        language_pack: pack,
        colors_settings: colors,
        celestial_points_settings: layout_points(&point_settings)?,
        aspects_settings: Vec::new(),
        external_view: option(values, "external_view")?.extract()?,
        transparent_background: option(values, "transparent_background")?.extract()?,
        show_degree_indicators: option(values, "show_degree_indicators")?.extract()?,
        show_aspect_icons: option(values, "show_aspect_icons")?.extract()?,
        show_motion_state: option(values, "show_motion_state")?.extract()?,
        show_aspect_movement: option(values, "show_aspect_movement")?.extract()?,
        show_zodiac_background_ring: option(values, "show_zodiac_background_ring")?.extract()?,
        glyph_size,
        show_out_of_bounds: option(values, "show_out_of_bounds")?.extract()?,
        show_house_position_comparison: option(values, "show_house_position_comparison")?
            .extract()?,
        show_cusp_position_comparison: option(values, "show_cusp_position_comparison")?
            .extract()?,
        show_diurnality: option(values, "show_diurnality")?.extract()?,
        show_relationship_score: option(values, "show_relationship_score")?.extract()?,
        show_polar_fallback_note: option(values, "show_polar_fallback_note")?.extract()?,
        show_ephemeris_notes: option(values, "show_ephemeris_notes")?.extract()?,
        ephemeris_note_labels,
        show_ayanamsa_value: option(values, "show_ayanamsa_value")?.extract()?,
        custom_title: option(values, "custom_title")?.extract()?,
        auto_size: option(values, "auto_size")?.extract()?,
        padding: option(values, "padding")?.extract()?,
    };
    Ok(DrawerSettings {
        options,
        point_settings,
        aspect_settings,
    })
}

/// Convert one complete public chart field without a second model validator.
fn chart_field<T: DeserializeOwned>(model: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
    extract_model(&model.getattr(name)?)
}

/// Convert current complete typed data once at the rendering boundary.
///
/// Canonical Pydantic inputs already own declaration validation. Subjects retain
/// their actual public class; all chart analyses and configurations are read
/// into the existing Core structs. The constructor's original first/second
/// object references remain authoritative if chart_data later replaces a slot.
/// No JSON model-document admission, calculation or partial Subject is used.
fn document(
    model: &Bound<'_, PyAny>,
    first_model: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
) -> PyResult<ChartData> {
    let first = crate::chart_factory::subject(first_model)?;
    let chart_type = chart_field(model, "chart_type")?;
    let aspects = chart_field(model, "aspects")?;
    let element_distribution = chart_field(model, "element_distribution")?;
    let quality_distribution = chart_field(model, "quality_distribution")?;
    let active_points = chart_field(model, "active_points")?;
    let active_aspects = chart_field(model, "active_aspects")?;
    if second.is_none() {
        let single_return_type = first.as_ref().return_type();
        Ok(ChartData::CanonicalSingle(Box::new(SingleChartData {
            chart_type,
            subject: first,
            aspects,
            element_distribution,
            quality_distribution,
            angularities: chart_field(model, "angularities")?,
            stelliums: chart_field(model, "stelliums")?,
            active_points,
            active_aspects,
            single_return_type,
            composite_info: None,
        })))
    } else {
        let second = crate::chart_factory::subject(second)?;
        let first_return_type = first.as_ref().return_type();
        let second_return_type = second.as_ref().return_type();
        Ok(ChartData::CanonicalDual(Box::new(DualChartData {
            chart_type,
            first_subject: first,
            second_subject: second,
            aspects,
            house_comparison: chart_field(model, "house_comparison")?,
            relationship_score: chart_field(model, "relationship_score")?,
            element_distribution,
            quality_distribution,
            first_subject_angularities: chart_field(model, "first_subject_angularities")?,
            first_subject_stelliums: chart_field(model, "first_subject_stelliums")?,
            second_subject_angularities: chart_field(model, "second_subject_angularities")?,
            second_subject_stelliums: chart_field(model, "second_subject_stelliums")?,
            active_points,
            active_aspects,
            first_return_type,
            second_return_type,
        })))
    }
}

/// Capture the public drawer fields once, before calling any renderer.
/// Delay conversion of drawing options until a stage needs them.
#[derive(pyo3::FromPyObject)]
pub(super) struct DrawerInputs<'py> {
    /// Native renderer selection, theme and callback state.
    #[pyo3(attribute("_state"))]
    state: Bound<'py, DrawerState>,
    /// Current single or dual chart data model.
    chart_data: Bound<'py, PyAny>,
    /// Primary subject from the chart or its public replacement.
    #[pyo3(attribute("first_obj"))]
    first: Bound<'py, PyAny>,
    /// Secondary subject, or None for single charts.
    #[pyo3(attribute("second_obj"))]
    second: Bound<'py, PyAny>,
    /// Collected primary points in wheel order.
    #[pyo3(attribute("available_kerykeion_celestial_points"))]
    first_points: Bound<'py, PyAny>,
    /// Collected secondary points, empty for single charts.
    #[pyo3(attribute("second_subject_celestial_points"))]
    second_points: Bound<'py, PyAny>,
    /// Paint names and their current CSS values.
    chart_colors_settings: Bound<'py, PyAny>,
    /// Point rows shared by the drawer's active views.
    planets_settings: Bound<'py, PyAny>,
    /// Aspect rows including any client metadata.
    aspects_settings: Bound<'py, PyAny>,
    /// Localized labels used by the selected renderer.
    language_settings: Bound<'py, PyAny>,
    /// Optional title override for the chart.
    custom_title: Bound<'py, PyAny>,
    /// Include the house position comparison panel.
    show_house_position_comparison: Bound<'py, PyAny>,
    /// Include the cusp position comparison panel.
    show_cusp_position_comparison: Bound<'py, PyAny>,
    /// Place natal planets outside the wheel.
    external_view: Bound<'py, PyAny>,
    /// Omit the chart background.
    transparent_background: Bound<'py, PyAny>,
    /// Display degree markers beside points.
    show_degree_indicators: Bound<'py, PyAny>,
    /// Include icons in the aspect list.
    show_aspect_icons: Bound<'py, PyAny>,
    /// Show whether the chart is diurnal.
    show_diurnality: Bound<'py, PyAny>,
    /// Mark direct and retrograde motion.
    show_motion_state: Bound<'py, PyAny>,
    /// Include out-of-bounds badges.
    show_out_of_bounds: Bound<'py, PyAny>,
    /// Mark applying and separating aspects.
    show_aspect_movement: Bound<'py, PyAny>,
    /// Show the relationship score when present.
    show_relationship_score: Bound<'py, PyAny>,
    /// Include the sidereal offset in the information panel.
    show_ayanamsa_value: Bound<'py, PyAny>,
    /// Show the note for a polar house fallback.
    show_polar_fallback_note: Bound<'py, PyAny>,
    /// Display notes describing ephemeris limitations.
    show_ephemeris_notes: Bound<'py, PyAny>,
    /// Allow content to expand the chart canvas.
    auto_size: Bound<'py, PyAny>,
}

impl<'py> DrawerInputs<'py> {
    pub(super) fn py(&self) -> Python<'py> {
        self.state.py()
    }

    pub(super) fn document(&self) -> PyResult<ChartData> {
        document(&self.chart_data, &self.first, &self.second)
    }

    pub(super) fn state(&self) -> PyResult<(ChartDrawerOptions, ReadyRenderer)> {
        let state = self.state.try_borrow()?;
        let options = state
            .options
            .clone()
            .ok_or_else(|| PyValueError::new_err("ChartDrawer is not initialized"))?;
        let renderer = match &state.renderer {
            RendererSelection::Pending => {
                return Err(PyValueError::new_err("ChartDrawer has no renderer"));
            }
            RendererSelection::Builtin => ReadyRenderer::Builtin,
            RendererSelection::Custom(renderer) => {
                ReadyRenderer::Custom(renderer.clone_ref(self.py()))
            }
        };
        Ok((options, renderer))
    }

    pub(super) fn public_options(
        &self,
        mut options: ChartDrawerOptions,
    ) -> PyResult<ChartDrawerOptions> {
        // Mutable public settings are declared inputs, captured once per render.
        options.colors_settings = depythonize(&self.chart_colors_settings)?;
        options.celestial_points_settings = render_rows(
            &self.planets_settings,
            &["id", "color", "name", "element_points", "label"],
        )?;
        options.aspects_settings = render_rows(
            &self.aspects_settings,
            &["color", "degree", "name", "is_major"],
        )?;
        options.language_pack = Some(depythonize(&self.language_settings)?);
        macro_rules! field {
            ($name:ident) => {
                options.$name = self.$name.extract()?;
            };
        }
        field!(custom_title);
        field!(show_house_position_comparison);
        field!(show_cusp_position_comparison);
        field!(external_view);
        field!(transparent_background);
        field!(show_degree_indicators);
        field!(show_aspect_icons);
        field!(show_diurnality);
        field!(show_motion_state);
        field!(show_out_of_bounds);
        field!(show_aspect_movement);
        field!(show_relationship_score);
        field!(show_ayanamsa_value);
        field!(show_polar_fallback_note);
        field!(show_ephemeris_notes);
        field!(auto_size);
        Ok(options)
    }
}

/// Project Core-selected locations back to the supplied canonical model objects.
fn point_instances<'py>(
    subject: &Bound<'py, PyAny>,
    sources: &[kerykeion_core::rendering::charts::RenderPointSource],
) -> PyResult<Bound<'py, PyList>> {
    use kerykeion_core::rendering::charts::RenderPointSource;
    let py = subject.py();
    let result = PyList::empty(py);
    let mut fixed_stars: Option<Bound<'py, PyAny>> = None;
    let mut midpoints: Option<Bound<'py, PyAny>> = None;
    for source in sources {
        let point = match source {
            RenderPointSource::Field(point) => subject.getattr(point.key().as_str())?,
            RenderPointSource::FixedStar(index) => {
                let values = match &mut fixed_stars {
                    Some(values) => values,
                    slot @ None => slot.insert(subject.getattr("fixed_stars")?),
                };
                values.get_item(*index)?
            }
            RenderPointSource::ActiveMidpoint(index) => {
                let values = match &mut midpoints {
                    Some(values) => values,
                    slot @ None => slot.insert(subject.getattr("active_midpoints")?),
                };
                values.get_item(*index)?
            }
        };
        result.append(point)?;
    }
    Ok(result)
}

/// Convert the public drawer's selected point channels once for this call.
fn display_points(
    inputs: &DrawerInputs<'_>,
) -> PyResult<(
    Vec<kerykeion_core::foundation::models::ChartPoint>,
    Vec<kerykeion_core::foundation::models::ChartPoint>,
)> {
    let channel = |values: &Bound<'_, PyAny>| -> PyResult<Vec<_>> {
        values
            .try_iter()?
            .map(|value| extract_model::<kerykeion_core::foundation::models::ChartPoint>(&value?))
            .collect()
    };
    Ok((
        channel(&inputs.first_points)?,
        channel(&inputs.second_points)?,
    ))
}

/// Initialize the facade from declared chart data and configuration.
#[pyfunction]
#[pyo3(signature = (*, drawer, registry, builtin_types, chart_data, values))]
fn drawer_typed_initialize<'py>(
    drawer: &Bound<'py, PyAny>,
    registry: &Bound<'py, PyDict>,
    builtin_types: &Bound<'py, PyTuple>,
    chart_data: &Bound<'py, PyAny>,
    values: &Bound<'py, PyDict>,
) -> PyResult<()> {
    let py = chart_data.py();
    let DrawerSettings {
        mut options,
        point_settings,
        aspect_settings,
    } = options(values)?;
    let models = py.import("kerykeion.schemas.models")?;
    if !chart_data.is_instance(&models.getattr("SingleChartDataModel")?)?
        && !chart_data.is_instance(&models.getattr("DualChartDataModel")?)?
    {
        let mut is_subject = false;
        for name in [
            "AstrologicalSubjectModel",
            "CompositeSubjectModel",
            "PlanetReturnModel",
        ] {
            is_subject |= chart_data.is_instance(&models.getattr(name)?)?;
        }
        let hint = if is_subject {
            " In v5, KerykeionChartSVG was built directly from a subject; in v6, compute the chart data first."
        } else {
            ""
        };
        return Err(application_error(
            py,
            format!(
                "ChartDrawer expects chart data from ChartDataFactory (SingleChartDataModel or DualChartDataModel), got {}.{hint}\nExample:\n    chart_data = ChartDataFactory.create_natal_chart_data(subject)\n    svg = ChartDrawer(chart_data).generate_svg_string()\nMigration guide: https://www.kerykeion.net/python-library/docs/v6/migration",
                chart_data.get_type().name()?
            ),
        ));
    }
    let attributes = PyDict::new(py);
    let kind: String = chart_data.getattr("chart_type")?.extract()?;
    let chart_type = ChartType::parse(&kind).map_err(|error| core_error(py, error))?;
    let first = chart_data.getattr(if chart_type.is_dual() {
        "first_subject"
    } else {
        "subject"
    })?;
    let second = if chart_type.is_dual() {
        chart_data.getattr("second_subject")?
    } else {
        py.None().into_bound(py)
    };
    let chart = document(chart_data, &first, &second)?;
    attributes.set_item("chart_data", chart_data)?;
    for name in ["chart_type", "active_points", "active_aspects"] {
        attributes.set_item(name, chart_data.getattr(name)?)?;
    }
    attributes.set_item("first_obj", &first)?;
    attributes.set_item("second_obj", &second)?;
    let chart_drawer = ChartDrawer::with_options(&chart, options.clone())
        .map_err(|error| core_error(py, error))?;
    let presentation = chart_drawer
        .presentation()
        .map_err(|error| render_error(py, error))?;
    for (name, value) in values {
        let name: String = name.extract()?;
        if name == "aspects_settings" {
            attributes.set_item("aspects_settings", &aspect_settings)?;
        } else if !matches!(
            name.as_str(),
            "theme"
                | "padding"
                | "style"
                | "show_zodiac_background_ring"
                | "glyph_size"
                | "language_pack"
                | "colors_settings"
                | "celestial_points_settings"
        ) {
            attributes.set_item(name.as_str(), value)?;
        }
    }
    attributes.set_item(
        "chart_colors_settings",
        pythonize(py, &options.colors_settings)?,
    )?;
    let active_point_names: HashSet<_> = presentation
        .active_settings
        .iter()
        .map(|setting| setting.name.as_str())
        .collect();
    for (row, projected) in point_settings.iter().zip(&presentation.points) {
        if projected.is_active == Some(true) && active_point_names.contains(projected.name.as_str())
        {
            row.cast::<PyDict>()?.set_item("is_active", true)?;
        }
    }
    for projected in &presentation.points[options.celestial_points_settings.len()..] {
        point_settings.append(pythonize(py, projected)?)?;
    }
    attributes.set_item("planets_settings", &point_settings)?;
    attributes.set_item("width", presentation.width)?;
    attributes.set_item("height", presentation.height)?;
    attributes.set_item("geolat", presentation.coordinates[0])?;
    attributes.set_item("geolon", presentation.coordinates[1])?;
    attributes.set_item("location", presentation.location)?;
    attributes.set_item(
        "main_radius",
        kerykeion_core::rendering::charts::MAIN_RADIUS,
    )?;
    for (name, value) in [
        "first_circle_radius",
        "second_circle_radius",
        "third_circle_radius",
    ]
    .into_iter()
    .zip(presentation.circle_radii)
    {
        attributes.set_item(name, value)?;
    }
    for (name, value) in ["fire", "earth", "air", "water"]
        .into_iter()
        .zip(presentation.element_totals)
    {
        attributes.set_item(name, value)?;
    }
    for (name, value) in ["cardinal", "fixed", "mutable"]
        .into_iter()
        .zip(presentation.quality_totals)
    {
        attributes.set_item(name, value)?;
    }
    attributes.set_item(
        "available_planets_setting",
        active_rows(
            &point_settings,
            &presentation.points,
            &presentation.first_settings,
        )?,
    )?;
    attributes.set_item(
        "all_available_planets_setting",
        active_rows(
            &point_settings,
            &presentation.points,
            &presentation.active_settings,
        )?,
    )?;
    attributes.set_item(
        "second_subject_available_planets_setting",
        active_rows(
            &point_settings,
            &presentation.points,
            &presentation.second_settings,
        )?,
    )?;
    attributes.set_item(
        "available_kerykeion_celestial_points",
        point_instances(&first, &presentation.first_point_sources)?,
    )?;
    attributes.set_item(
        "second_subject_celestial_points",
        if second.is_none() {
            PyList::empty(py)
        } else {
            point_instances(&second, &presentation.second_point_sources)?
        },
    )?;
    if let Some(notice) = presentation.crowding_notice {
        crate::diagnostics::python_logger(py, "kerykeion.charts.drawer")?
            .call_method1("warning", (notice,))?;
    }
    attributes.set_item("aspects_list", chart_data.getattr("aspects")?)?;
    attributes.set_item(
        "color_style_tag",
        options.theme.map(|theme| theme.css()).unwrap_or(""),
    )?;
    attributes.set_item("language_settings", pythonize(py, &options.language_pack)?)?;
    drop(chart_drawer);
    options.celestial_points_settings.clear();
    let state = Py::new(
        py,
        DrawerState {
            initial_theme: options.theme,
            options: Some(options),
            renderer: RendererSelection::Pending,
            warned: HashSet::new(),
            prepared_sections: None,
        },
    )?;
    drawer.setattr("_state", &state)?;
    for (name, value) in attributes {
        drawer.setattr(name.cast::<pyo3::types::PyString>()?, value)?;
    }
    // An extension may read the public fields or change the theme during
    // initialization. Never hold a state borrow across its constructor.
    let class = renderer_class(&kind, registry)?;
    let builtin = builtin_types.iter().any(|candidate| candidate.is(&class));
    let renderer = if builtin {
        None
    } else {
        Some(class.call1((drawer,))?.unbind())
    };
    state.try_borrow_mut(py)?.select_renderer(renderer);
    Ok(())
}

#[derive(Clone)]
struct PreparedRendererSections {
    fields: HashMap<String, String>,
    /// The sidereal info stage may run later or more than once in a custom
    /// renderer. Retain the converted inputs and run it only when requested.
    sidereal_info: Option<Arc<PreparedRendererInfo>>,
}

struct PreparedRendererInfo {
    chart: ChartData,
    options: ChartDrawerOptions,
}

struct PythonRenderer<'py> {
    renderer: Bound<'py, PyAny>,
    state: Bound<'py, DrawerState>,
    dual_wheel: bool,
    sidereal_info: Option<Arc<PreparedRendererInfo>>,
}

impl<'py> PythonRenderer<'py> {
    fn callback_fields(
        &self,
        fields: &HashMap<String, TemplateValue>,
        prepared: &HashMap<String, String>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let values = pythonize(self.renderer.py(), fields)?.cast_into::<PyDict>()?;
        // The public renderer starts with the wheel slots present and empty.
        for key in [
            "makeZodiac",
            "transitRing",
            "degreeRing",
            "background_circle",
            "first_circle",
            "second_circle",
            "third_circle",
            "makeHouses",
            "makePlanets",
            "makeAspects",
        ] {
            values.set_item(key, "")?;
        }
        // The Python callback receives integer canvas dimensions and floating
        // layout offsets. The dual-wheel title starts from an integer offset.
        for key in ["chart_width", "chart_height"] {
            if let Some(value) = prepared.get(key) {
                let dimension = value
                    .parse::<i64>()
                    .map_err(|_| PyValueError::new_err("invalid canvas dimension"))?;
                values.set_item(key, dimension)?;
            }
        }
        for key in [
            "houses_and_planets_translate_y",
            "aspect_grid_translate_y",
            "aspect_list_translate_y",
            "elements_translate_y",
            "qualities_translate_y",
        ] {
            if let Some(TemplateValue::Integer(offset)) = fields.get(key) {
                values.set_item(key, *offset as f64)?;
            }
        }
        if !self.dual_wheel
            && let Some(TemplateValue::Integer(offset)) = fields.get("title_translate_y")
        {
            values.set_item("title_translate_y", *offset as f64)?;
        }
        Ok(values)
    }
}

impl TemplateRenderer for PythonRenderer<'_> {
    type Error = PyErr;
    fn render(
        &mut self,
        fields: &mut HashMap<String, TemplateValue>,
        prepared: &HashMap<String, String>,
    ) -> PyResult<()> {
        let previous =
            self.state
                .try_borrow_mut()?
                .prepared_sections
                .replace(PreparedRendererSections {
                    fields: prepared.clone(),
                    sidereal_info: self.sidereal_info.clone(),
                });
        let result: PyResult<()> = (|| {
            let values = self.callback_fields(fields, prepared)?;
            self.renderer.call_method1("render", (&values,))?;
            *fields = depythonize(values.as_any())?;
            Ok(())
        })();
        self.state.try_borrow_mut()?.prepared_sections = previous;
        result?;
        Ok(())
    }

    fn validate_chart_template(
        &mut self,
        fields: &mut HashMap<String, TemplateValue>,
    ) -> PyResult<()> {
        let canonical = validate_model(self.renderer.py(), "ChartTemplateModel", fields)?;
        *fields = extract_model_as(&canonical, "ChartTemplateModel")?;
        Ok(())
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct DrawerTypedGenerateRequest<'py> {
    inputs: DrawerInputs<'py>,
    variant: pyo3::pybacked::PyBackedStr,
    minify: bool,
    remove_css_variables: bool,
    custom_title: Option<String>,
    style: Bound<'py, PyAny>,
    ring: Bound<'py, PyAny>,
    glyph: Bound<'py, PyAny>,
}

/// Render a typed chart, invoking only a selected documented custom renderer.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(super) fn drawer_typed_generate<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<String> {
    let DrawerTypedGenerateRequest {
        inputs,
        variant: bound_variant,
        minify,
        remove_css_variables,
        custom_title,
        style: bound_style,
        ring: bound_ring,
        glyph: bound_glyph,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "inputs",
            "variant",
            "minify",
            "remove_css_variables",
            "custom_title",
            "style",
            "ring",
            "glyph",
        ],
        &[
            "inputs",
            "variant",
            "minify",
            "remove_css_variables",
            "custom_title",
            "style",
            "ring",
            "glyph",
        ],
    )?;
    generate(
        &inputs,
        SvgRequest {
            variant: bound_variant.as_str(),
            minify,
            remove_css_variables,
            custom_title,
            style: &bound_style,
            ring: &bound_ring,
            glyph: &bound_glyph,
        },
    )
    .map(|generated| generated.svg)
}

struct Generated {
    svg: String,
    chart: ChartData,
    external_view: bool,
    style: ChartStyle,
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct DrawerTypedSaveRequest<'py> {
    inputs: DrawerInputs<'py>,
    variant: pyo3::pybacked::PyBackedStr,
    output_path: Option<std::path::PathBuf>,
    filename: Option<String>,
    minify: bool,
    remove_css_variables: bool,
    custom_title: Option<String>,
    style: Bound<'py, PyAny>,
    ring: Bound<'py, PyAny>,
    glyph: Bound<'py, PyAny>,
}

/// Save a typed render through the same Core path and file-output service.
#[pyfunction]
#[pyo3(signature = (**request))]
fn drawer_typed_save<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<PendingSvgFile> {
    let DrawerTypedSaveRequest {
        inputs,
        variant: bound_variant,
        output_path,
        filename,
        minify,
        remove_css_variables,
        custom_title,
        style: bound_style,
        ring: bound_ring,
        glyph: bound_glyph,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "inputs",
            "variant",
            "output_path",
            "filename",
            "minify",
            "remove_css_variables",
            "custom_title",
            "style",
            "ring",
            "glyph",
        ],
        &[
            "inputs",
            "variant",
            "output_path",
            "filename",
            "minify",
            "remove_css_variables",
            "custom_title",
            "style",
            "ring",
            "glyph",
        ],
    )?;
    let variant = bound_variant.as_str();
    let generated = generate(
        &inputs,
        SvgRequest {
            variant,
            minify,
            remove_css_variables,
            custom_title,
            style: &bound_style,
            ring: &bound_ring,
            glyph: &bound_glyph,
        },
    )?;
    let suffix = match (variant, generated.style) {
        ("grid", _) => " - Aspect Grid Only",
        ("wheel", ChartStyle::Classic) => " - Classic Wheel Only",
        ("wheel", ChartStyle::Modern) => " - Modern Wheel Only",
        (_, ChartStyle::Classic) => " - Classic",
        (_, ChartStyle::Modern) => " - Modern",
    };
    let filename = filename.unwrap_or_else(|| {
        kerykeion_core::rendering::charts::default_filename_suffix(
            &generated.chart,
            generated.external_view,
            suffix,
        )
    });
    Ok(PendingSvgFile {
        svg: generated.svg,
        output_path,
        filename,
    })
}

#[pyclass(module = "kerykeion._native")]
struct PendingSvgFile {
    #[pyo3(get)]
    svg: String,
    output_path: Option<std::path::PathBuf>,
    filename: String,
}

#[pymethods]
impl PendingSvgFile {
    fn write(&self, py: Python<'_>) -> PyResult<()> {
        // Match Path(directory) / filename without resolving symlinks or `..`.
        // In particular a save to `.` announces `chart.svg`, not `./chart.svg`.
        let directory = self.output_path.as_ref().map(|path| {
            path.components()
                .filter(|part| *part != std::path::Component::CurDir)
                .collect::<std::path::PathBuf>()
        });
        let (_, notice) = py
            .detach(|| {
                kerykeion_core::rendering::charts::write_svg_file_with_receipt(
                    &self.svg,
                    directory.as_deref(),
                    &self.filename,
                )
            })
            .map_err(|error| match error {
                kerykeion_core::KerykeionError::IoError { message, .. } => {
                    application_error(py, message)
                }
                error => core_error(py, error),
            })?;
        // Respect redirected sys.stdout and propagate stream failures after I/O.
        let output = py.import("sys")?.getattr("stdout")?;
        if !output.is_none() {
            output.call_method1("write", (notice,))?;
            output.call_method1("write", ("\n",))?;
        }
        Ok(())
    }
}

/// SVG export options, with Python overrides kept unconverted until needed.
struct SvgRequest<'a, 'py> {
    variant: &'a str,
    minify: bool,
    remove_css_variables: bool,
    custom_title: Option<String>,
    style: &'a Bound<'py, PyAny>,
    ring: &'a Bound<'py, PyAny>,
    glyph: &'a Bound<'py, PyAny>,
}

fn generate(inputs: &DrawerInputs<'_>, request: SvgRequest<'_, '_>) -> PyResult<Generated> {
    let SvgRequest {
        variant,
        minify,
        remove_css_variables,
        custom_title,
        style,
        ring,
        glyph,
    } = request;
    let py = inputs.py();
    let variant = svg_variant(variant)
        .ok_or_else(|| PyValueError::new_err(format!("Unknown SVG variant: {variant}")))?;
    let (options, renderer) = inputs.state()?;
    if matches!(variant, SvgVariant::Full) && matches!(renderer, ReadyRenderer::Builtin) {
        inputs.chart_colors_settings.get_item("paper_0")?;
    }
    let options = inputs.public_options(options)?;
    let chart = inputs.document()?;
    let note_subjects = if options.show_ephemeris_notes {
        super::ephemeris_notes::render_subjects(&chart, &inputs.first, &inputs.second)?
    } else {
        None
    };
    let render_options = SvgRenderOptions {
        minify,
        remove_css_variables,
        custom_title,
        style: (!style.is_instance_of::<DrawerUnset>() && variant != SvgVariant::AspectGrid)
            .then_some(style)
            .map(style_value)
            .transpose()?,
        show_zodiac_background_ring: (!ring.is_instance_of::<DrawerUnset>()
            && variant != SvgVariant::AspectGrid)
            .then_some(ring)
            .map(|value| value.extract())
            .transpose()?,
        glyph_size: (!glyph.is_instance_of::<DrawerUnset>() && variant != SvgVariant::AspectGrid)
            .then_some(glyph)
            .map(glyph_value)
            .transpose()?,
    };
    let external_view = options.external_view;
    let effective_style = render_options.style.unwrap_or(options.style);
    let (first_points, second_points) = display_points(inputs)?;
    let layout_logger = super::chart_wheels::ClassicLayoutLogger::capture(py)?;
    let diagnostic = |record: &kerykeion_core::rendering::charts::ClassicLayoutDiagnostic| {
        layout_logger.emit(record)
    };
    let custom_options = matches!(&renderer, ReadyRenderer::Custom(_)).then(|| options.clone());
    let drawer = ChartDrawer::with_options(&chart, options)
        .map_err(|error| core_error(py, error))?
        .with_display_points(&first_points, &second_points)
        .with_ephemeris_note_subjects(note_subjects.as_deref());
    let draws_classic_wheel =
        variant != SvgVariant::AspectGrid && effective_style == ChartStyle::Classic;
    let mut drawer = if draws_classic_wheel && layout_logger.enabled() {
        drawer.with_layout_diagnostics(Some(&diagnostic))
    } else {
        drawer
    };
    if variant != SvgVariant::AspectGrid {
        let pending = drawer.pending_classic_only_warnings(effective_style);
        for (name, message) in &pending {
            let first_report = inputs.state.try_borrow_mut()?.warned.insert(*name);
            if first_report {
                crate::diagnostics::python_logger(py, "kerykeion.charts.drawer")?
                    .call_method1("warning", (message,))?;
            }
        }
        drawer =
            drawer.with_reported_classic_only_warnings(pending.into_iter().map(|(name, _)| name));
    }
    let mut warning = None;
    let mut postprocess = |svg: &str, minify, remove_css_variables| {
        let mut resources =
            kerykeion_core::rendering::charts::NativeSvgResources::lazy(std::io::stdout());
        let (svg, notice) =
            kerykeion_core::rendering::charts::apply_svg_post_processing_with_notices(
                svg,
                minify,
                remove_css_variables,
                &mut resources,
            );
        warning = notice;
        Ok(svg)
    };
    let result = match renderer {
        ReadyRenderer::Builtin => py
            .detach(move || {
                let drawer = drawer.with_sidereal_name_lookup(&info::sidereal_name);
                match variant {
                    SvgVariant::Full => {
                        drawer.render_with_postprocessor(&render_options, &mut postprocess)
                    }
                    SvgVariant::Wheel => {
                        drawer.render_wheel_with_postprocessor(&render_options, &mut postprocess)
                    }
                    SvgVariant::AspectGrid => drawer
                        .render_aspect_grid_with_postprocessor(&render_options, &mut postprocess),
                }
            })
            .map_err(|error| render_error(py, error))?,
        ReadyRenderer::Custom(renderer) => drawer
            .render_variant_with_renderer_and_postprocessor(
                variant,
                &render_options,
                &mut PythonRenderer {
                    renderer: renderer.into_bound(py),
                    state: inputs.state.clone(),
                    dual_wheel: drawer.second_subject_fields().is_some(),
                    sidereal_info: custom_options
                        .filter(|_| drawer.first_subject_fields().sidereal_mode().is_some())
                        .map(|options| {
                            Arc::new(PreparedRendererInfo {
                                chart: chart.clone(),
                                options,
                            })
                        }),
                },
                &mut |svg, minify, css| py.detach(|| postprocess(svg, minify, css)),
            )
            .map_err(|error| match error {
                RendererError::Template(error) => render_error(py, error),
                RendererError::Callback(error) => error,
            })?,
    };
    if let Some(warning) = warning {
        py.import("logging")?.call_method1("warning", (warning,))?;
    }
    Ok(Generated {
        svg: result.svg,
        chart,
        external_view,
        style: effective_style,
    })
}

#[pyfunction]
#[pyo3(signature = (*, row_index, drop))]
fn drawer_info_clear_width(py: Python<'_>, row_index: u8, drop: f64) -> PyResult<f64> {
    kerykeion_core::rendering::charts::info_row_clear_width(row_index, drop)
        .map_err(|error| render_error(py, error))
}

#[pyfunction]
#[pyo3(signature = (*, text, budget, ellipsis_symbol, font_size))]
fn drawer_truncate_info(text: &str, budget: f64, ellipsis_symbol: &str, font_size: f64) -> String {
    kerykeion_core::rendering::info_rows::truncate_to_width(
        text,
        budget,
        ellipsis_symbol,
        font_size,
    )
}

fn with_current_drawer<T>(
    owner: &DrawerInputs<'_>,
    access: impl FnOnce(&ChartDrawer<'_>, bool) -> T,
) -> PyResult<T> {
    let (options, _) = owner.state()?;
    let options = owner.public_options(options)?;
    let aspect_table = options.double_chart_aspect_grid_type == DoubleChartAspectGridType::Table;
    let chart = owner.document()?;
    let drawer = ChartDrawer::with_options(&chart, options)
        .map_err(|error| core_error(owner.py(), error))?;
    Ok(access(&drawer, aspect_table))
}

#[pyfunction]
#[pyo3(signature = (*, owner, chart_type, include_comparison))]
fn drawer_renderer_width(
    owner: DrawerInputs<'_>,
    chart_type: &str,
    include_comparison: bool,
) -> PyResult<i64> {
    let kind = ChartType::parse(chart_type).map_err(|error| core_error(owner.py(), error))?;
    with_current_drawer(&owner, |_, aspect_table| {
        kerykeion_core::rendering::charts::initial_renderer_width(
            kind,
            aspect_table,
            include_comparison,
        )
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, chart_type, wheel_right))]
fn drawer_renderer_minimum_width(
    owner: DrawerInputs<'_>,
    chart_type: &str,
    wheel_right: f64,
) -> PyResult<i64> {
    let kind = ChartType::parse(chart_type).map_err(|error| core_error(owner.py(), error))?;
    with_current_drawer(&owner, |_, _| {
        kerykeion_core::rendering::charts::renderer_minimum_width(kind, wheel_right)
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner))]
fn drawer_comparison_point_label(owner: DrawerInputs<'_>) -> PyResult<String> {
    with_current_drawer(&owner, |drawer, _| drawer.comparison_point_label())
}

#[pyfunction]
#[pyo3(signature = (*, owner))]
fn drawer_comparison_cusp_label(owner: DrawerInputs<'_>) -> PyResult<String> {
    with_current_drawer(&owner, |drawer, _| drawer.comparison_cusp_label())
}

use kerykeion_core::rendering::charts::ChartSection;

/// Supply a built-in section using the selected drawer.
fn renderer_section(
    drawer: DrawerInputs<'_>,
    fields: &Bound<'_, PyDict>,
    section: ChartSection,
) -> PyResult<()> {
    let py = drawer.py();
    let caller_fields = fields.clone().unbind();
    let written = Mutex::new(Vec::new());
    let lookup = |mode, prefix: SiderealNameRowPrefix<'_>| {
        info::renderer_sidereal_name(mode, prefix, &caller_fields, &written)
    };
    let prepared = drawer.state.try_borrow()?.prepared_sections.clone();
    let values = match prepared {
        Some(prepared) => {
            let mut fields = prepared.fields;
            if matches!(section, ChartSection::Info)
                && let Some(snapshot) = prepared.sidereal_info
            {
                ChartDrawer::with_options(&snapshot.chart, snapshot.options.clone())
                    .map_err(|error| core_error(py, error))?
                    .with_sidereal_name_lookup(&lookup)
                    .set_renderer_info_rows(&mut fields)
                    .map_err(|error| render_error(py, error))?;
            }
            fields
        }
        None => {
            let (options, _) = drawer.state()?;
            let options = drawer.public_options(options)?;
            let chart = drawer.document()?;
            let (first_points, second_points) = display_points(&drawer)?;
            let drawer = ChartDrawer::with_options(&chart, options)
                .map_err(|error| core_error(py, error))?
                .with_display_points(&first_points, &second_points);
            let drawer = if matches!(section, ChartSection::Info) {
                drawer.with_sidereal_name_lookup(&lookup)
            } else {
                drawer
            };
            drawer
                .renderer_sections()
                .map_err(|error| render_error(py, error))?
        }
    };
    let written = written
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (key, value) in kerykeion_core::rendering::charts::renderer_section_fields(&values, section)
    {
        if !written.contains(&key.as_str()) {
            fields.set_item(key, value)?;
        }
    }
    Ok(())
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_wheel(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Wheel)
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_circles(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Circles)
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_aspects(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Aspects)
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_info(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Info)
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_grids(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Grids)
}

#[pyfunction]
#[pyo3(signature = (*, drawer, fields))]
fn drawer_render_comparison(drawer: DrawerInputs<'_>, fields: &Bound<'_, PyDict>) -> PyResult<()> {
    renderer_section(drawer, fields, ChartSection::Comparison)
}

#[pyfunction]
fn drawer_setup_circles() -> PyResult<()> {
    Err(PyNotImplementedError::new_err(
        "Subclasses must implement setup_circles",
    ))
}

#[pyfunction]
fn drawer_setup_aspects() -> PyResult<()> {
    Err(PyNotImplementedError::new_err(
        "Subclasses must implement setup_aspects",
    ))
}

#[pyfunction]
fn drawer_setup_info_sections() -> PyResult<()> {
    Err(PyNotImplementedError::new_err(
        "Subclasses must implement setup_info_sections",
    ))
}

#[pyfunction]
fn drawer_setup_grids() -> PyResult<()> {
    Err(PyNotImplementedError::new_err(
        "Subclasses must implement setup_grids",
    ))
}

#[pyfunction]
#[pyo3(signature = (*, fields))]
fn drawer_empty_comparison(fields: &Bound<'_, PyDict>) -> PyResult<()> {
    fields.set_item("makeHouseComparisonGrid", "")
}

fn renderer_class<'py>(
    chart_type: &str,
    registry: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    registry
        .get_item(chart_type)?
        .ok_or_else(|| PyValueError::new_err(format!("Unknown chart type: {chart_type}")))
}

/// Select the registered class for the caller's documented Python extension.
#[pyfunction]
#[pyo3(signature = (*, chart_type, registry))]
fn drawer_renderer_class<'py>(
    chart_type: &str,
    registry: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    renderer_class(chart_type, registry)
}

/// Set the native theme and return the CSS for the public sheet.
#[pyfunction]
#[pyo3(signature = (*, state, theme))]
fn drawer_typed_theme(
    mut state: PyRefMut<'_, DrawerState>,
    theme: Option<&str>,
) -> PyResult<&'static str> {
    let theme = theme.map(ChartThemeName::parse).transpose().map_err(|_| {
        application_error(
            state.py(),
            format!(
                "Theme {} is not available. Set None for default theme.",
                theme.unwrap_or("None"),
            ),
        )
    })?;
    if let Some(options) = &mut state.options {
        options.theme = theme;
    }
    Ok(theme.map(|value| value.css()).unwrap_or(""))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct OffsetFields {
    wheel: f64,
    grid: f64,
    aspect_grid: f64,
    aspect_list: f64,
    title: f64,
    elements: f64,
    qualities: f64,
    lunar_phase: f64,
    bottom_left: f64,
}

impl From<OffsetFields> for VerticalOffsets {
    fn from(fields: OffsetFields) -> Self {
        Self {
            wheel: fields.wheel,
            grid: fields.grid,
            aspect_grid: fields.aspect_grid,
            aspect_list: fields.aspect_list,
            title: fields.title,
            elements: fields.elements,
            qualities: fields.qualities,
            lunar_phase: fields.lunar_phase,
            bottom_left: fields.bottom_left,
        }
    }
}

fn offset_fields<'py>(
    py: Python<'py>,
    fields: impl IntoIterator<Item = (&'static str, f64)>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    for (name, value) in fields {
        result.set_item(name, value)?;
    }
    Ok(result)
}

#[pyfunction]
#[pyo3(signature = (*, values, delta))]
fn drawer_shift_bottom(
    py: Python<'_>,
    values: OffsetFields,
    delta: f64,
) -> PyResult<Bound<'_, PyDict>> {
    let mut offsets = VerticalOffsets::from(values);
    offsets.shift_bottom_anchored_elements(delta);
    offset_fields(
        py,
        [
            ("wheel", offsets.wheel),
            ("aspect_grid", offsets.aspect_grid),
            ("aspect_list", offsets.aspect_list),
            ("lunar_phase", offsets.lunar_phase),
            ("bottom_left", offsets.bottom_left),
        ],
    )
}

#[pyfunction]
#[pyo3(signature = (*, values, shift))]
fn drawer_shift_top(
    py: Python<'_>,
    values: OffsetFields,
    shift: f64,
) -> PyResult<Bound<'_, PyDict>> {
    let mut offsets = VerticalOffsets::from(values);
    offsets.shift_top_elements(shift);
    offset_fields(
        py,
        [
            ("grid", offsets.grid),
            ("title", offsets.title),
            ("elements", offsets.elements),
            ("qualities", offsets.qualities),
        ],
    )
}

#[pyfunction]
#[pyo3(signature = (*, values))]
fn drawer_get_offsets(py: Python<'_>, values: OffsetFields) -> PyResult<Bound<'_, PyDict>> {
    let offsets = VerticalOffsets::from(values);
    offset_fields(
        py,
        [
            ("wheel", offsets.wheel),
            ("grid", offsets.grid),
            ("aspect_grid", offsets.aspect_grid),
            ("aspect_list", offsets.aspect_list),
            ("title", offsets.title),
            ("elements", offsets.elements),
            ("qualities", offsets.qualities),
            ("lunar_phase", offsets.lunar_phase),
            ("bottom_left", offsets.bottom_left),
        ],
    )
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    info::register(module)?;
    module.add_function(wrap_pyfunction!(drawer_shift_bottom, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_shift_top, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_get_offsets, module)?)?;
    module.add_class::<DrawerState>()?;
    module.add_class::<PendingSvgFile>()?;
    module.add("DRAWER_UNSET", Py::new(module.py(), DrawerUnset)?)?;
    module.add_function(wrap_pyfunction!(drawer_typed_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_typed_generate, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_typed_save, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_info_clear_width, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_truncate_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_renderer_width, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_renderer_minimum_width, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_comparison_point_label, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_comparison_cusp_label, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_wheel, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_circles, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_aspects, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_grids, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_render_comparison, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_setup_circles, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_setup_aspects, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_setup_info_sections, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_setup_grids, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_empty_comparison, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_renderer_class, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_typed_theme, module)?)?;
    Ok(())
}

#[cfg(test)]
mod language_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn private_svg_variant_admission_is_exact_and_exhaustive() {
        assert_eq!(svg_variant("full"), Some(SvgVariant::Full));
        assert_eq!(svg_variant("wheel"), Some(SvgVariant::Wheel));
        assert_eq!(svg_variant("grid"), Some(SvgVariant::AspectGrid));
        for unsupported in ["", "bogus", "Full", "grid "] {
            assert_eq!(svg_variant(unsupported), None);
        }
    }

    #[test]
    fn language_defaults_and_overrides_are_independent() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let defaults = validated_language(py, "EN", None).unwrap();
            let overrides = json!({
                "info": "override",
                "celestial_points": {"Sun": "Sol"},
                "ignored_extra": "not a public field"
            });
            let merged = validated_language(py, "EN", Some(overrides)).unwrap();
            assert_eq!(merged["info"], json!("override"));
            assert_eq!(merged["celestial_points"]["Sun"], json!("Sol"));
            assert_eq!(merged["celestial_points"]["Moon"], json!("Moon"));
            assert!(merged.get("ignored_extra").is_none());
            assert_eq!(defaults["info"], json!("Info"));
            assert_eq!(defaults["celestial_points"]["Sun"], json!("Sun"));
            assert_eq!(validated_language(py, "EN", None).unwrap(), defaults);
        });
    }

    #[test]
    fn language_errors_keep_public_validation() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let selected = crate::settings_bridge::builtin_language(py, ChartLanguage::Fr).unwrap();
            selected.set_item("info", py.None()).unwrap();
            selected
                .set_item("celestial_points", "invalid nested fields")
                .unwrap();
            let class = py
                .import("kerykeion.schemas.settings_models")
                .unwrap()
                .getattr("KerykeionLanguageModel")
                .unwrap();
            let expected = class.call((), Some(&selected)).unwrap_err();
            let actual = validated_language(
                py,
                "FR",
                Some(json!({
                    "info": null, "celestial_points": "invalid nested fields",
                })),
            )
            .unwrap_err();
            assert!(actual.get_type(py).is(expected.get_type(py)));
            assert_eq!(
                actual.value(py).str().unwrap().to_str().unwrap(),
                expected.value(py).str().unwrap().to_str().unwrap()
            );

            let values = PyDict::new(py);
            values.set_item("chart_language", "XX").unwrap();
            values.set_item("language_pack", py.None()).unwrap();
            let error = options(&values).err().unwrap();
            assert_eq!(error.get_type(py).name().unwrap(), "KerykeionException");
            assert!(
                error
                    .value(py)
                    .str()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("chart_language 'XX' is not available.")
            );
        });
    }
}
