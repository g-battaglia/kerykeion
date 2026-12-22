//! Typed public aspect factory boundaries and canonical result construction.

use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model, validate_fields, validate_model};
use kerykeion_core::analysis::aspects::{
    self, ActiveAspectConfig, Aspect, AspectFrame, AspectOptions, AspectPointField,
    AspectPointInput, AspectRuntimeSettings, AspectSetting, AspectSubjectInput,
};
use kerykeion_core::foundation::models::BaseSubject;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

/// Extract only the stored components, retaining canonical numeric admission.
fn point_input(point: &Bound<'_, PyAny>) -> PyResult<AspectPointInput> {
    let py = point.py();
    let fields = PyDict::new(py);
    // Only immutable declaration keys are retained. Each point field is still
    // read once, in the same order, before canonical numeric extraction.
    for name in [
        pyo3::intern!(py, "name"),
        pyo3::intern!(py, "abs_pos"),
        pyo3::intern!(py, "speed"),
        pyo3::intern!(py, "declination"),
    ] {
        fields.set_item(name, point.getattr(name)?)?;
    }
    extract_model(fields.as_any())
}

/// Snapshot common aspect inputs once without constructing a partial subject.
/// Canonical parent owners and unused point/model metadata remain in Python.
fn subject_input(
    value: &Bound<'_, PyAny>,
    fields: &[AspectPointField],
    fixed_stars: Vec<AspectPointInput>,
) -> PyResult<AspectSubjectInput> {
    let points = fields
        .iter()
        .copied()
        .filter_map(|field| {
            let value = match value.getattr(field.key().as_str()) {
                Ok(value) if value.is_none() => return None,
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            Some(point_input(&value).map(|point| (field, point)))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let py = value.py();
    let frame = PyDict::new(py);
    for name in [
        pyo3::intern!(py, "zodiac_type"),
        pyo3::intern!(py, "perspective_type"),
        pyo3::intern!(py, "sidereal_mode"),
        pyo3::intern!(py, "custom_ayanamsa_t0"),
        pyo3::intern!(py, "custom_ayanamsa_ayan_t0"),
    ] {
        frame.set_item(name, value.getattr(name)?)?;
    }
    Ok(AspectSubjectInput {
        name: value.getattr(pyo3::intern!(py, "name"))?.extract()?,
        active_points: extract_model(&value.getattr(pyo3::intern!(py, "active_points"))?)?,
        points,
        fixed_stars,
        frame: extract_model::<AspectFrame>(frame.as_any())?,
    })
}

fn subject_stars(value: &Bound<'_, PyAny>) -> PyResult<Vec<AspectPointInput>> {
    value
        .getattr(pyo3::intern!(value.py(), "fixed_stars"))?
        .try_iter()?
        .map(|point| point.and_then(|point| point_input(&point)))
        .collect()
}

/// Capture both star lists once before sharing the canonical field-selection plan.
fn subject_inputs(
    first: &Bound<'_, PyAny>,
    second: Option<&Bound<'_, PyAny>>,
    runtime: &AspectRuntimeSettings,
) -> PyResult<(AspectSubjectInput, Option<AspectSubjectInput>)> {
    let first_stars = subject_stars(first)?;
    let second_stars = second.map(subject_stars).transpose()?;
    let star_names = first_stars
        .iter()
        .chain(second_stars.iter().flatten())
        .map(|point| point.name.clone())
        .collect::<Vec<_>>();
    let fields = aspects::aspect_input_fields(&runtime.celestial, &star_names);
    let first = subject_input(first, &fields, first_stars)?;
    let second = second
        .zip(second_stars)
        .map(|(value, stars)| subject_input(value, &fields, stars))
        .transpose()?;
    Ok((first, second))
}

pub(crate) fn settings(
    base: &Bound<'_, PyAny>,
    celestial: &Bound<'_, PyAny>,
    defaults: &Bound<'_, PyAny>,
    axes: Vec<String>,
    artifacts: &Bound<'_, PyAny>,
) -> PyResult<AspectRuntimeSettings> {
    let mut aspects = Vec::new();
    let degree_key = pyo3::intern!(base.py(), "degree");
    let name_key = pyo3::intern!(base.py(), "name");
    for item in base.try_iter()? {
        let item = item?;
        aspects.push(AspectSetting {
            degree: item.get_item(degree_key)?.extract()?,
            name: item.get_item(name_key)?.extract()?,
            orb: 0.0,
        });
    }
    let mut result = AspectRuntimeSettings {
        celestial: extract_model(celestial)?,
        aspects,
        active: extract_model(defaults)?,
        axes,
        artifacts: Vec::new(),
        orb_point_order: None,
    };
    result.artifacts = artifact_pairs(artifacts)?;
    Ok(result)
}
fn artifact_pairs(value: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    value
        .try_iter()?
        .map(|pair| {
            let names = pair?
                .try_iter()?
                .map(|name| name?.extract())
                .collect::<PyResult<Vec<String>>>()?;
            match names.as_slice() {
                [one, two] => Ok((one.clone(), two.clone())),
                _ => Err(PyValueError::new_err(
                    "same-chart artifact pairs must contain two point names",
                )),
            }
        })
        .collect()
}
pub(crate) fn aspect_models<'py>(
    py: Python<'py>,
    aspects: &[Aspect],
) -> PyResult<Bound<'py, PyList>> {
    PyList::new(
        py,
        aspects
            .iter()
            .map(|row| validate_model(py, "AspectModel", row))
            .collect::<PyResult<Vec<_>>>()?,
    )
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct AspectFactoryLongitudinalRequest<'py> {
    dual: bool,
    first: Bound<'py, PyAny>,
    second: Option<Bound<'py, PyAny>>,
    active_points: Option<Vec<String>>,
    active_aspects: Option<Bound<'py, PyAny>>,
    axis_orb_limit: Option<f64>,
    adjustments: Bound<'py, PyAny>,
    strategy: String,
    first_fixed: bool,
    second_fixed: bool,
    default_active: Bound<'py, PyAny>,
    base_settings: Bound<'py, PyAny>,
    celestial_settings: Bound<'py, PyAny>,
    axes: Vec<String>,
    artifacts: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn aspect_factory_longitudinal<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = crate::convert::request::extract::<AspectFactoryLongitudinalRequest<'py>>(
        request_python,
        request,
        &[
            "dual",
            "first",
            "second",
            "active_points",
            "active_aspects",
            "axis_orb_limit",
            "adjustments",
            "strategy",
            "first_fixed",
            "second_fixed",
            "default_active",
            "base_settings",
            "celestial_settings",
            "axes",
            "artifacts",
        ],
        &[
            "dual",
            "first",
            "second",
            "active_points",
            "active_aspects",
            "axis_orb_limit",
            "adjustments",
            "strategy",
            "first_fixed",
            "second_fixed",
            "default_active",
            "base_settings",
            "celestial_settings",
            "axes",
            "artifacts",
        ],
    )?;
    longitudinal_aspects(request)
}

fn longitudinal_aspects<'py>(
    request: AspectFactoryLongitudinalRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let AspectFactoryLongitudinalRequest {
        dual,
        first: bound_first,
        second: bound_second,
        active_points,
        active_aspects: bound_active_aspects,
        axis_orb_limit,
        adjustments: bound_adjustments,
        strategy: bound_strategy,
        first_fixed,
        second_fixed,
        default_active: bound_default_active,
        base_settings: bound_base_settings,
        celestial_settings: bound_celestial_settings,
        axes,
        artifacts: bound_artifacts,
    } = request;
    let first = &bound_first;
    let second = bound_second.as_ref();
    let active_aspects = bound_active_aspects.as_ref();
    let adjustments = &bound_adjustments;
    let strategy = bound_strategy.as_str();
    let default_active = &bound_default_active;
    let base_settings = &bound_base_settings;
    let celestial_settings = &bound_celestial_settings;
    let artifacts = &bound_artifacts;
    let py = first.py();
    let (point_orb_adjustments, order) = crate::orb_adjustments::table(adjustments)?;
    let mut runtime = settings(
        base_settings,
        celestial_settings,
        default_active,
        axes,
        artifacts,
    )?;
    runtime.orb_point_order = Some(order);
    let active_aspects = active_aspects
        .map(extract_model::<Vec<ActiveAspectConfig>>)
        .transpose()?;
    let options = AspectOptions {
        active_points,
        active_aspects,
        axis_orb_limit,
        point_orb_adjustments,
        orb_strategy: crate::orb_adjustments::strategy(strategy)?,
        allow_cross_frame: false,
    };
    if dual {
        crate::relationship_score::require_subject_models(
            first,
            second.ok_or_else(|| PyValueError::new_err("dual aspects require a second subject"))?,
        )?;
    }
    let (first_value, second_value) = subject_inputs(first, second, &runtime)?;
    let ephe = CapturedEphe::capture(py)?;
    let operation = if ephe.original("difdeg2n") {
        None
    } else {
        Some(ephe.operation("difdeg2n")?)
    };
    let geometry = |one, two| match operation {
        None => Ok(aspects::difdeg2n(one, two)),
        Some(operation) => operation
            .call1((one, two))
            .and_then(|value| value.extract())
            .map_err(callback_error),
    };
    let sink = |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    let fields = PyDict::new(py);
    let (aspects, points, active) =
        if let Some(second_value) = second_value.as_ref().filter(|_| dual) {
            let result = aspects::dual_chart_aspects_from_inputs(
                &first_value,
                second_value,
                &options,
                kerykeion_core::analysis::aspects::FixedAspectSubjects {
                    first: first_fixed,
                    second: second_fixed,
                },
                &runtime,
                &geometry,
                Some(&sink),
            )
            .map_err(|error| core_error(py, error))?;
            fields.set_item("first_subject", first)?;
            fields.set_item("second_subject", second)?;
            (result.aspects, result.active_points, result.active_aspects)
        } else {
            let result = aspects::single_chart_aspects_from_input(
                &first_value,
                &options,
                &runtime,
                &geometry,
                Some(&sink),
            )
            .map_err(|error| core_error(py, error))?;
            fields.set_item("subject", first)?;
            (result.aspects, result.active_points, result.active_aspects)
        };
    fields.set_item("aspects", aspect_models(py, &aspects)?)?;
    fields.set_item("active_points", points)?;
    fields.set_item("active_aspects", pythonize::pythonize(py, &active)?)?;
    validate_fields(
        py,
        if dual {
            "DualChartAspectsModel"
        } else {
            "SingleChartAspectsModel"
        },
        fields.as_any(),
    )
}

#[pyfunction]
#[pyo3(signature=(*, first, second, active_points, orb, celestial_settings, artifacts))]
fn aspect_factory_declination<'py>(
    first: &Bound<'py, PyAny>,
    second: Option<&Bound<'py, PyAny>>,
    active_points: Option<Vec<String>>,
    orb: f64,
    celestial_settings: &Bound<'py, PyAny>,
    artifacts: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    let py = first.py();
    let defaults = AspectRuntimeSettings::default();
    let runtime = AspectRuntimeSettings {
        celestial: extract_model(celestial_settings)?,
        artifacts: artifact_pairs(artifacts)?,
        ..defaults
    };
    let (first_value, second_value) = subject_inputs(first, second, &runtime)?;
    let sink = |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    let result = aspects::declination_aspects_from_inputs(
        &first_value,
        second_value.as_ref(),
        active_points.as_deref(),
        orb,
        &runtime,
        Some(&sink),
    )
    .map_err(|error| core_error(py, error))?;
    aspect_models(py, &result)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct AspectFactoryAliasRequest<'py> {
    dual: bool,
    first: Bound<'py, PyAny>,
    second: Option<Bound<'py, PyAny>>,
    active_points: Option<Vec<String>>,
    active_aspects: Option<Bound<'py, PyAny>>,
    axis_orb_limit: Option<f64>,
    default_active: Bound<'py, PyAny>,
    base_settings: Bound<'py, PyAny>,
    celestial_settings: Bound<'py, PyAny>,
    axes: Vec<String>,
    artifacts: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn aspect_factory_alias<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let AspectFactoryAliasRequest {
        dual,
        first: bound_first,
        second: bound_second,
        active_points,
        active_aspects: bound_active_aspects,
        axis_orb_limit,
        default_active: bound_default_active,
        base_settings: bound_base_settings,
        celestial_settings: bound_celestial_settings,
        axes,
        artifacts: bound_artifacts,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "dual",
            "first",
            "second",
            "active_points",
            "active_aspects",
            "axis_orb_limit",
            "default_active",
            "base_settings",
            "celestial_settings",
            "axes",
            "artifacts",
        ],
        &[
            "dual",
            "first",
            "second",
            "active_points",
            "active_aspects",
            "axis_orb_limit",
            "default_active",
            "base_settings",
            "celestial_settings",
            "axes",
            "artifacts",
        ],
    )?;
    let py = bound_first.py();
    let message = if dual {
        kerykeion_core::analysis::aspects::aliases::SYNASTRY_WARNING
    } else {
        kerykeion_core::analysis::aspects::aliases::NATAL_WARNING
    };
    let kwargs = PyDict::new(py);
    kwargs.set_item("stacklevel", 2)?;
    py.import("warnings")?.getattr("warn")?.call(
        (
            message,
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
        Some(&kwargs),
    )?;
    longitudinal_aspects(AspectFactoryLongitudinalRequest {
        dual,
        first: bound_first,
        second: bound_second,
        active_points,
        active_aspects: bound_active_aspects,
        axis_orb_limit,
        adjustments: py.None().into_bound(py),
        strategy: "max_explicit".to_owned(),
        first_fixed: false,
        second_fixed: false,
        default_active: bound_default_active,
        base_settings: bound_base_settings,
        celestial_settings: bound_celestial_settings,
        axes,
        artifacts: bound_artifacts,
    })
}

#[pyfunction]
#[pyo3(signature = (*, first, second))]
fn aspect_common_points(first: Vec<String>, second: Vec<String>) -> Vec<String> {
    aspects::find_common_active_points(&first, &second)
}
#[pyfunction]
#[pyo3(signature = (*, first, second))]
fn aspect_same_frame(first: &Bound<'_, PyAny>, second: &Bound<'_, PyAny>) -> PyResult<()> {
    crate::relationship_score::require_subject_models(first, second)?;
    let one: BaseSubject = extract_model(first)?;
    let two: BaseSubject = extract_model(second)?;
    aspects::require_same_frame(&one, &two).map_err(|error| core_error(first.py(), error))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(aspect_factory_longitudinal, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_factory_declination, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_factory_alias, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_common_points, module)?)?;
    module.add_function(wrap_pyfunction!(aspect_same_frame, module)?)?;
    Ok(())
}
